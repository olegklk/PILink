---
title: RPC Client Implementation
tags: [impl, rpc, tcp]
related: [[pi_rpc_protocol]], [[pi_link_architecture]], [[device_cheatsheet]]
---

# PiRpcClient Implementation

> Реализация TCP JSONL клиента для PI RPC протокола.

## Архитектура

```rust
PiRpcClient
├── state: RpcState (Disconnected/Connecting/Connected/Error)
├── current_model: Option<Model>
├── available_models: Vec<Model>
├── token_usage: TokenUsage
├── current_session: Option<Session>
├── stream: Option<TcpStream> (non-blocking)
├── read_buf: Vec<u8> (JSONL буфер)
└── streaming_text: String (assembly)
```

## Ключевые моменты реализации

### 1. TCP + PTY relay

**Проблема:** PI daemon требует PTY (pseudo-terminal). Обычный pipe stdin не работает — PI зависает.

**Решение:** Mac запускает `_stage/relay/pi_relay.py` — Python PTY relay:
```bash
PYTHONUNBUFFERED=1 python3 _stage/relay/pi_relay.py --port 9900
```
Relay: `fork()` → PTY slave → `pi --mode rpc --no-session`. PTY master ↔ TCP socket.

### 2. Handshake при коннекте

При `RpcState::Disconnected → Connecting → Connected`:
```rust
// Автоматически запрашиваем текущее состояние
send_raw(r#"{"type":"get_state"}"#);
send_raw(r#"{"type":"get_available_models"}"#);
```

Ответ `get_state` → обновляет `current_model` (если `Some`) и `token_usage.limit` (contextWindow).

Ответ `get_available_models` → обновляет `available_models` (276 моделей у меня).

### 3. Streaming: all message_update types → Session

```rust
// Text blocks:
Event: message_update { assistantMessageEvent.type: "text_start" }
  → finalize any pending thinking block
  → push new Message { role: Assistant, content: "" } placeholder
  → streaming_active = true

Event: message_update { assistantMessageEvent.type: "text_delta", delta: "Hello " }
  → streaming_text += delta
  → update_assistant_message()

Event: message_update { assistantMessageEvent.type: "text_end" }
  → finalize streaming for this text block

// Thinking blocks (separate from text!):
Event: message_update { assistantMessageEvent.type: "thinking_start" }
  → finalize any pending text block (text and thinking are never merged)
  → push new Message { role: Thinking, content: "" } placeholder
  → streaming_active = true

Event: message_update { assistantMessageEvent.type: "thinking_delta", delta: "Let me..." }
  → streaming_text += delta
  → update_assistant_message()

Event: message_update { assistantMessageEvent.type: "thinking_end" }
  → finalize streaming for this thinking block

// Tool calls (argument streaming):
Event: message_update { assistantMessageEvent.type: "toolcall_start" }
  → flush pending streaming text as separate assistant message
  → push new Message { role: System, content: "⚙ Using tool: <name>" }

Event: message_update { assistantMessageEvent.type: "toolcall_delta", delta: ... }
  → append truncated argument snippet to last System message
  → format: "⚙ Using tool: <name> (<args>)"

Event: message_update { assistantMessageEvent.type: "toolcall_end" }
  → close arguments paren on the System message if open
  → streaming_active = false
```

### 4. agent_settled → Done

```rust
Event: agent_settled
  → session.status = SessionStatus::Done
  → finalize_streaming() // очистить streaming_text, assistant_msg_idx
```

### 5. Token usage tracking

```rust
// Из message.usage (вложенный в message_update)
// Context size = input tokens (including cache), NOT output
let input = json_num_field(&usage_block, "input").unwrap_or(0);
let cache_read = json_num_field(&usage_block, "cacheRead").unwrap_or(0);
let cache_write = json_num_field(&usage_block, "cacheWrite").unwrap_or(0);
self.token_usage.used = input + cache_read + cache_write;
self.token_usage.cost_usd = json_num_field_as_f64(&cost_block, "total").unwrap_or(0.0);
```

**Важно:** `token_usage.used` показывает размер контекста **последнего шага**, а не сумму всех запросов. Это отражает реальное использование контекстного окна.

- При стриминге: `try_update_usage()` извлекает из каждого assistant message
- Для исторических сессий: relay передаёт `last_tokens` из последнего assistant message
- `get_session_stats` обновляет только `cost_usd`, не перезаписывая `used`

### 6. Lightweight JSON парсеры

**Без `serde_json`** — чтобы не тянуть dependency. Пишем вручную:
- `json_extract_object(json, "key")` — извлекает `{...}` блока
- `json_str_field(json, "key")` — извлекает `"value"`
- `json_num_field(json, "key")` — извлекает число
- `json_split_jsonl(buf)` — разделяет буфер по `\n`

### 7. Автопереподключение

Если `RpcState::Error` → в `poll()` пытается `try_connect()` снова.

Если `RpcState::Disconnected` → в `poll()` пытается `try_connect()` при первом вызове.

### 8. Конфигурация

Переменные окружения:
- `PI_RPC_HOST` (default: `192.168.1.2` — Anbernic USB)
- `PI_RPC_PORT` (default: `9900`)

На Mac: `PI_RPC_HOST=127.0.0.1 PI_RPC_PORT=9900 ./target/release/pi-link`

### 9. Pending prompt (view mode → live session)

**Проблема:** При отправке промпта в историческую сессию, загруженную в view mode:
1. `switch_session()` ставит `status=Working` (плейсхолдер) → `send_message_smart` отправляет `follow_up` (не `prompt`!) → сообщение в пустую очередь
2. `get_messages` response перезаписывает `session.messages` старыми данными → текст пользователя мелькает и исчезает

**Решение:** `send_message_smart` проверяет `loading_history` и откладывает промпт в `pending_prompt`. После прихода `get_messages` (session status=Done), `handle_get_messages_response` отправляет отложенный промпт через `send_prompt()`.

```rust
// send_message_smart: loading_history=true → stash
self.pending_prompt = Some(content.to_string());

// handle_get_messages_response: after session.messages = parsed
if let Some(pending) = self.pending_prompt.take() {
    self.send_prompt(&pending);
}
```

## Тесты

```bash
cargo test
# 8 unit tests passing (json escape, field parsing, etc.)
```

## Файлы

- `stt-comparator/src/session.rs` — PiRpcClient + JSONL parsers (~900 строк)
- `_stage/relay/pi_relay.py` — PTY TCP relay (Mac)

## Коммиты

- `feat(task05): Real PI RPC client with JSONL over TCP` — `3ddfd74`
- `fix(task05): PTY relay, auto-init models, Mac text fallback` — `986fd18`
- `fix(ui): Pin hint bar to bottom edge + center + button + real model init` — `06e1d62`
- `fix(session): pending_prompt — defer send when switch_session is in flight` — `3fa602d`

## Дальнейшее развитие

- Extension UI response handling (для Task 06 AnswerSelector)
- Reconnection backoff (сейчас retry на каждом poll)
- SSH-based transport альтернатива (если TCP relay недоступен)
