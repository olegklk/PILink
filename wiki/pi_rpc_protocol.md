---
title: PI RPC Protocol
tags: [rpc, protocol, pi-daemon]
related: [[pi_link_architecture]], [[anbernic_setup]], [[rpc_client_implementation]]
---

# PI RPC Protocol

> Полный справочник JSONL-протокола PI agent в headless режиме.
> Источник: [официальная документация](https://pi.dev/docs/latest/rpc).
>
> Обновлено: 2026-08-06 — добавлены `cycle_thinking_level`, `get_available_thinking_levels`,
> `abort_retry`, `get_fork_messages`, `get_entries`, `get_tree`, `get_last_assistant_text`,
> `get_commands`, Extension UI протокол.

## Транспорт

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

### JSONL через stdin/stdout

- **Команды** → stdin (один JSON-объект на строку, разделитель `\n`)
- **Ответы** ← stdout (JSON с `type: "response"`)
- **События** ← stdout (JSON events, без поля `id`)

⚠️ Строго LF (`\n`) как разделитель. Node.js `readline` НЕ подходит (сплитит также на `U+2028`/`U+2029`).

Все команды поддерживают опциональный `id` для request/response корреляции.

---

## Команды (commands)

### Промпты и сообщения

| Команда | Поля | Назначение |
|---|---|---|
| `prompt` | `message`, `images?`, `streamingBehavior?` | Отправить user prompt |
| `steer` | `message`, `images?` | Steering-сообщение во время работы агента |
| `follow_up` | `message`, `images?` | Follow-up после завершения агента |
| `abort` | — | Прервать текущую операцию |

**`prompt`** — базовая команда:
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
- Без `streamingBehavior` во время streaming → ошибка

**`steer`** — рулевое сообщение (доставляется после tool calls текущего turn):
```json
{"type": "steer", "message": "Stop and do this instead"}
```

**`follow_up`** — отложенное сообщение (доставляется когда агент завершится):
```json
{"type": "follow_up", "message": "After you're done, also do this"}
```

### Сессии

| Команда | Поля | Назначение |
|---|---|---|
| `new_session` | `parentSession?` | Новая сессия (может быть отменена extension) |
| `switch_session` | `sessionPath` | Переключить файл сессии |
| `fork` | `entryId` | Форк от user message на active branch |
| `clone` | — | Дублировать текущую ветку в новую сессию |
| `get_messages` | — | Все сообщения разговора |
| `get_entries` | `since?` | Все entries (append-only, с курсором) |
| `get_tree` | — | Сессия как дерево entries |
| `get_fork_messages` | — | User messages доступные для форка |
| `get_last_assistant_text` | — | Текст последнего assistant-ответа |
| `set_session_name` | `name` | Display name сессии |

**`get_state`** — текущее состояние:
```json
{"type": "get_state"}
```
Ответ:
```json
{
  "data": {
    "model": {...},
    "thinkingLevel": "medium",
    "isStreaming": false,
    "isCompacting": false,
    "steeringMode": "all",
    "followUpMode": "one-at-a-time",
    "sessionFile": "/path/to/session.jsonl",
    "sessionId": "abc123",
    "sessionName": "my-feature-work",
    "autoCompactionEnabled": true,
    "messageCount": 5,
    "pendingMessageCount": 0
  }
}
```

**`get_entries`** — append-only entries с курсором:
```json
{"type": "get_entries", "since": "abc123"}
```
Ответ содержит `leafId` — id текущего leaf entry (null для пустой сессии).

### Модели

| Команда | Поля | Назначение |
|---|---|---|
| `set_model` | `provider`, `modelId` | Переключить модель |
| `cycle_model` | — | Следующая доступная модель |
| `get_available_models` | — | Список всех сконфигурированных моделей |

**`cycle_model`** ответ содержит `model` + `thinkingLevel` + `isScoped`.

### Thinking level

> Команды управления thinking level (`set_thinking_level`, `cycle_thinking_level`,
> `get_available_thinking_levels`) и описание уровней вынесены в [[thinking_levels]].

### Режимы доставки сообщений

| Команда | Поля | Назначение |
|---|---|---|
| `set_steering_mode` | `mode` | Как доставлять steer-сообщения |
| `set_follow_up_mode` | `mode` | Как доставлять follow-up сообщения |

Режимы: `"all"` (все сразу) / `"one-at-a-time"` (по одному за turn, default).

### Компакция и retry

| Команда | Поля | Назначение |
|---|---|---|
| `compact` | `customInstructions?` | Ручная компакция контекста |
| `set_auto_compaction` | `enabled` | вкл/выкл авто-компакцию |
| `set_auto_retry` | `enabled` | вкл/выкл авто-retry на 5xx/rate limit |
| `abort_retry` | — | Отменить in-progress retry |

**`compact`** ответ:
```json
{
  "data": {
    "summary": "...",
    "firstKeptEntryId": "abc123",
    "tokensBefore": 150000,
    "estimatedTokensAfter": 32000,
    "usage": {"input": 32000, "output": 1200, ...},
    "details": {}
  }
}
```

### Bash (прямое выполнение)

| Команда | Поля | Назначение |
|---|---|---|
| `bash` | `command`, `id?` | Выполнить shell-команду (без LLM tool call) |
| `abort_bash` | — | Отменить running bash |

Вывод стримится как `bash_execution_update` events. Результат попадает в LLM-контекст
только при следующем `prompt` (конвертируется в `UserMessage`).

### Статистика и экспорт

| Команда | Поля | Назначение |
|---|---|---|
| `get_session_stats` | — | Токены, стоимость, контекст |
| `export_html` | `outputPath?` | Экспорт в HTML |

**`get_session_stats`** ответ:
```json
{
  "data": {
    "tokens": {"input": 50000, "output": 10000, "cacheRead": 40000, ...},
    "cost": 0.45,
    "contextUsage": {"tokens": 60000, "contextWindow": 200000, "percent": 30}
  }
}
```

### Команды extensions

| Команда | Поля | Назначение |
|---|---|---|
| `get_commands` | — | Доступные команды (extensions, prompts, skills) |

Каждая команда: `{name, description, source, location?, path?}`.
`source`: `"extension"` / `"prompt"` / `"skill"`.
Вызываются через `prompt` с префиксом `/name`.

---

## События (events stream)

| Событие | Описание |
|---|---|
| `agent_start` | Начало обработки prompt |
| `agent_end` | Один low-level run завершён (`willRetry`?) |
| `agent_settled` | Полная стабилизация (нет retry, compaction, queued continuation) |
| `turn_start` / `turn_end` | Turn = assistant response + tool calls + results |
| `message_start` / `message_end` | Message begins/completes |
| `message_update` | Streaming delta (text/thinking/toolcall) |
| `bash_execution_update` | Вывод прямого `bash`-команды (chunk) |
| `tool_execution_start` / `_update` / `_end` | Tool execution lifecycle |
| `queue_update` | Steering/follow-up queue changed |
| `compaction_start` / `compaction_end` | Compaction lifecycle |
| `auto_retry_start` / `auto_retry_end` | Auto-retry lifecycle |
| `summarization_retry_scheduled` / `_attempt_start` / `_finished` | Retry для summarization ошибок |
| `extension_error` | Extension threw error |

### `message_update` — streaming deltas

```json
{
  "type": "message_update",
  "assistantMessageEvent": {
    "type": "text_delta",
    "contentIndex": 0,
    "delta": "Hello "
  }
}
```

Delta types: `text_start`, `text_delta`, `text_end`, `thinking_start`, `thinking_delta`,
`thinking_end`, `toolcall_start`, `toolcall_delta`, `toolcall_end`.

`message_update` НЕ содержит cumulative snapshot. Клиент собирает из `message_start` + deltas.
`message_end.message` — authoritative.

### `agent_settled` — главный сигнал завершения

Когда приходит `agent_settled`, агент полностью завершил работу. Сигнал для UI что
сессия перешла в Done/WaitingUserInput.

### `tool_execution_*` — lifecycle tool

```json
{"type": "tool_execution_start", "toolCallId": "call_abc", "toolName": "bash", "args": {...}}
{"type": "tool_execution_update", "toolCallId": "call_abc", "partialResult": {...}}
{"type": "tool_execution_end", "toolCallId": "call_abc", "result": {...}, "isError": false}
```

`partialResult` в update содержит accumulated output (не delta).

---

## Extension UI протокол

> Протокол взаимодействия extensions с UI (dialog methods, fire-and-forget, формат
> запроса/ответа, ограничения RPC) вынесен в [[extension_ui_protocol]].

---

## Типы сообщений

> Структуры сообщений (UserMessage, AssistantMessage, ToolResultMessage,
> BashExecutionMessage, Model object) вынесены в [[rpc_message_types]].

---

## Транспорт для PI Link (Anbernic → Mac)

> Транспортный слой (варианты моста, PTY relay, init phase) описан в [[pi_link_architecture]].
> Реализация клиента — в [[rpc_client_implementation]].

---

## Маппинг PiRpcClient → RPC

> Таблица соответствия методов PiRpcClient RPC-командам и детали обновления модели
> вынесены в [[rpc_client_implementation]].

## Источники

- Официальная документация: https://pi.dev/docs/latest/rpc
- Исходники PiRpcClient: `stt-comparator/src/session.rs`
- PTY relay: `_stage/relay/pi_relay.py`
