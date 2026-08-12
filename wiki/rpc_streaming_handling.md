---
title: RPC Streaming Handling
tags: [rpc, streaming, impl]
related: [[rpc_client_implementation]], [[pi_rpc_protocol]]
---

# RPC Streaming Handling

> Обработка streaming-событий message_update и token usage в PiRpcClient.
> Вынесено из [[rpc_client_implementation]].

## Streaming: all message_update types → Session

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

## agent_settled → Done

```rust
Event: agent_settled
  → session.status = SessionStatus::Done
  → finalize_streaming() // очистить streaming_text, assistant_msg_idx
```

## Token usage tracking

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

## Связанные wiki-страницы

- [[rpc_client_implementation]] — общая архитектура PiRpcClient, handshake, JSON-парсеры
- [[pi_rpc_protocol]] — полный RPC протокол: команды, события, PTY, JSONL
