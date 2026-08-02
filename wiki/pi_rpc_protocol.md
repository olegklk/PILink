---
title: PI RPC Protocol
tags: [rpc, protocol, pi-daemon]
related: [[pi_link_architecture]], [[anbernic_setup]], [[rpc_client_implementation]]
---

# PI RPC Protocol

> PI agent работает в headless режиме через JSONL протокол. Эта страница — полный справочник протокола, основанный на [документации](https://pi.dev/docs/latest/rpc).

## Архитектура

PI agent запускается как:
```bash
pi --mode rpc [options]
```

Ключевые опции:
- `--provider <name>` — LLM provider (anthropic, openai, google, ...)
- `--model <pattern>` — ID модели (`provider/id[:thinking]`)
- `--name <name>` / `-n <name>` — display-name сессии
- `--no-session` — без persistence
- `--session-dir <path>` — кастомная директория сессий

### Транспорт: JSONL через stdin/stdout

- **Команды** → stdin (один JSON-объект на строку, разделитель `\n`)
- **Ответы** ← stdout (JSON с `type: "response"`)
- **События** ← stdout (JSON events, без поля `id`)

⚠️ **Важно:** строго LF (`\n`) как разделитель. Node.js `readline` НЕ подходит (он сплитит также на `U+2028`/`U+2029`).

Все команды поддерживают опциональный `id` для request/response корреляции.

## Команды

| Команда | Назначение |
|---|---|
| `prompt` | Отправить user prompt (с опц. images, streamingBehavior) |
| `steer` | Steering-сообщение во время работы агента |
| `follow_up` | Follow-up после завершения агента |
| `abort` | Прервать текущую операцию |
| `new_session` | Новая сессия |
| `get_state` | Текущее состояние (модель, стриминг, компакция, ...) |
| `get_messages` | Все сообщения разговора |
| `set_model` | Переключить модель (provider + modelId) |
| `cycle_model` | Следующая модель |
| `get_available_models` | Список всех моделей |
| `set_thinking_level` | off/minimal/low/medium/high/xhigh/max |
| `set_steering_mode` | all / one-at-a-time |
| `set_follow_up_mode` | all / one-at-a-time |
| `compact` | Ручная компакция контекста |
| `set_auto_compaction` | вкл/выкл авто-компакцию |
| `set_auto_retry` | вкл/выкл авто-retry на 5xx/rate limit |
| `bash` | Выполнить shell-команду (без LLM tool call) |
| `abort_bash` | Отменить running bash |
| `get_session_stats` | Токены, стоимость, контекст |
| `export_html` | Экспорт в HTML |
| `switch_session` | Переключить файл сессии |
| `fork` | Форк от user message |
| `clone` | Дублировать текущую ветку |
| `get_entries` | Все entries (append-only, с курсором since) |
| `get_tree` | Сессия как дерево |
| `get_last_assistant_text` | Текст последнего assistant-ответа |
| `set_session_name` | Display name сессии |
| `get_commands` | Доступные команды (extensions, prompts, skills) |

### Формат prompt:
```json
{"id": "req-1", "type": "prompt", "message": "Hello!"}
```

С изображениями:
```json
{"type": "prompt", "message": "...", "images": [{"type": "image", "data": "base64...", "mimeType": "image/png"}]}
```

Во время streaming — указать `streamingBehavior`:
- `"steer"` — доставить после текущего turn (tool calls), перед следующим LLM-вызовом
- `"followUp"` — доставить когда агент полностью завершится

## События (events stream)

| Событие | Описание |
|---|---|
| `agent_start` | Начало обработки |
| `agent_end` | Один low-level run завершён (может быть retry) |
| `agent_settled` | Полная стабилизация (нет retry, compaction retry, queued continuation) |
| `turn_start` / `turn_end` | Turn = assistant response + tool calls + results |
| `message_start` / `message_end` | Message begins/completes |
| `message_update` | Streaming delta (text, thinking, toolcall) |
| `tool_execution_start/update/end` | Tool execution lifecycle |
| `queue_update` | Steering/follow-up queue changed |
| `compaction_start` / `compaction_end` | Compaction lifecycle |
| `auto_retry_start` / `auto_retry_end` | Auto-retry lifecycle |
| `summarization_retry_*` | Retry для summarization ошибок |
| `extension_error` | Extension threw error |

### Ключевой event для streaming: `message_update`
```json
{
  "type": "message_update",
  "message": {...},
  "assistantMessageEvent": {
    "type": "text_delta",
    "contentIndex": 0,
    "delta": "Hello ",
    "partial": {...}
  }
}
```

Delta types: `start`, `text_start`, `text_delta`, `text_end`, `thinking_start`, `thinking_delta`, `thinking_end`, `toolcall_start`, `toolcall_delta`, `toolcall_end`, `done`, `error`.

### agent_settled — главный сигнал завершения
Когда приходит `agent_settled`, агент полностью завершил работу (нет pending retry, compaction, follow-up). Это сигнал для UI что сессия перешла в Done/WaitingUserInput.

## Extension UI протокол

Extensions могут запрашивать user interaction через `extension_ui_request`/`extension_ui_response` (подпротокол поверх base JSONL).

**Dialog methods** (блокирующие, требуют ответа):
- `select` — выбор из списка → `value`
- `confirm` — yes/no → `confirmed: true/false`
- `input` — свободный текст → `value`
- `editor` — multiline → `value`

**Fire-and-forget** (без ответа):
- `notify`, `setStatus`, `setWidget`, `setTitle`, `set_editor_text`

Это важно для [[tasks#Task 06]] (AnswerSelector) — PI agent через extension может запрашивать выбор варианта ответа.

## Типы сообщений

### UserMessage:
```json
{"role": "user", "content": "Hello!", "timestamp": 1733234567890, "attachments": []}
```

### AssistantMessage:
```json
{
  "role": "assistant",
  "content": [
    {"type": "text", "text": "Hello!"},
    {"type": "thinking", "thinking": "..."},
    {"type": "toolCall", "id": "call_123", "name": "bash", "arguments": {"command": "ls"}}
  ],
  "api": "anthropic-messages",
  "provider": "anthropic",
  "model": "claude-sonnet-4-20250514",
  "usage": {"input": 100, "output": 50, ...},
  "stopReason": "stop"
}
```

### ToolResultMessage:
```json
{
  "role": "toolResult",
  "toolCallId": "call_123",
  "toolName": "bash",
  "content": [{"type": "text", "text": "..."}],
  "isError": false
}
```

## Модель (Model object):
```json
{
  "id": "claude-sonnet-4-20250514",
  "name": "Claude Sonnet 4",
  "api": "anthropic-messages",
  "provider": "anthropic",
  "baseUrl": "https://api.anthropic.com",
  "reasoning": true,
  "input": ["text", "image"],
  "contextWindow": 200000,
  "maxTokens": 16384,
  "cost": {"input": 3.0, "output": 15.0, "cacheRead": 0.3, "cacheWrite": 3.75}
}
```

## Транспорт для PI Link (Anbernic → Mac)

**Факт:** PI RPC — это JSONL over stdin/stdout процесса. Anbernic подключается к Mac по WiFi (`192.168.1.209`) или по USB CDC-NCM (`192.168.44.2`).

### Варианты моста:

| Вариант | Схема | Плюсы | Минусы |
|---|---|---|---|
| A: SSH + stdio relay | `ssh mac 'pi --mode rpc'` → stdin/stdout over SSH | Простейший, без доп. серверов | Один SSH per session, нужно управлять mux |
| **B: TCP stdio relay на Mac** ✅ | `pi_relay.py` (PTY) → TCP 9900; Anbernic: TcpStream → 9900 | Простой TCP, легко в Rust | Нужно держать relay-процесс на Mac |
| C: WebSocket wrapper на Mac | HTTP/WS server → relay в pi --mode rpc | Самый гибкий, мульти-сессия | Нужно писать WS-сервер |
| D: HTTP SSE wrapper | POST /prompt → SSE events | REST-подобный, легко отлаживать | Нужно писать HTTP-сервер |

### ⚠️ Критически важно: PTY

PI agent требует **PTY (pseudo-terminal)** — через обычный pipe stdin он не обрабатывает RPC команды (зависает). [[rpc_client_implementation]] использует Python relay с `pty.openpty()`.

**Запуск relay на Mac:**
```bash
cd /Users/olegkolokolov/Projects/PIAssistent
PYTHONUNBUFFERED=1 python3 _stage/relay/pi_relay.py --port 9900
```

**Подключение с Anbernic:**
```bash
# На Anbernic:
export PI_RPC_HOST=192.168.1.5   # IP вашего Mac
export PI_RPC_PORT=9900
/storage/roms/ports/PI-Link.sh
```

### Init phase (протокол подключения)

После TCP-коннекта, **до** того как relay начнёт форкать PI, клиент (PI-Link) отправляет init-сообщение:

```json
{"type":"init","cwd":"/Users/oleg/Projects/PIAssistent"}
```

Relay читает это сообщение (таймаут 3 сек), извлекает `cwd` и `pi_cmd` (опционально), и использует их при запуске PI:
- `cwd` → `os.chdir()` перед `os.execvp()`
- `pi_cmd` → переопределяет `DEFAULT_CMD`
- Если init не пришёл → используются дефолты relay (`--cwd` аргумент и `pi --mode rpc -c`)

**PI по умолчанию:** `pi --mode rpc -c` — запускается в режиме продолжения последней сессии.

**Flow:**
```
Client (Anbernic)          Relay (Mac)
    │                          │
    ├─ TCP connect ────────────►
    │                          ├─ read_init_message (3s timeout)
    ├─ {init, cwd: "/path"} ──►
    │                          ├─ os.chdir(cwd)
    │                          ├─ fork → execvp("pi", ["pi", "--mode", "rpc", "-c"])
    │                          ├─ relay loop: socket ↔ PTY
    │◄── PI stdout (JSONL) ────┤
    ├─ get_available_models ──►│
    │◄── models event ─────────┤
    │                          │
```

## Маппинг PiRpcClient методов (stub → real)

См. [[rpc_client_implementation]] для деталей реализации.

| Stub метод | RPC команда | Комментарий |
|---|---|---|
| `new()` | TCP connect | Инициализация соединения |
| `start_session(prompt)` | `{"type": "prompt", "message": "..."}` | + слушать events до `agent_settled` |
| `send_prompt(content)` | `{"type": "prompt", "message": "..."}` | Новый turn в **существующей** сессии (idle→новый turn). НЕ `follow_up` — он зависает в очереди после settled |
| `send_message(content)` | `{"type": "follow_up", "message": "..."}` | Только если агент **работает** (ставится в очередь, доставляется после текущего turn) |
| `poll()` | Читать TCP stdout lines, парсить events | text_delta → append, agent_settled → Done |
| `close_session()` | `{"type": "abort"}` + close | Отмена + закрытие |
| `set_model(model)` | `{"type": "set_model", "provider": "...", "modelId": "..."}` | Переключение модели |
| `get_available_models()` | `{"type": "get_available_models"}` | Список моделей |
| `get_session_stats()` | `{"type": "get_session_stats"}` | Токены, стоимость |

## Источники

- Официальная документация: https://pi.dev/docs/latest/rpc
- Исходники PiRpcClient: `stt-comparator/src/session.rs`
- PTY relay: `_stage/relay/pi_relay.py`
