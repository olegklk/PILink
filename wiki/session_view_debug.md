---
title: Session View Debug
tags: [debug, session, session_messages, loading]
related: [[pi_link_architecture]], [[pi_rpc_protocol]], [[rpc_client_implementation]]
---

# Session View — Диагностика «Loading session…»

> При открытии страницы сессии (SessionView) иногда вместо сообщений висит «Loading session…».
> Эта страница — справочник по логированию и типичным failure modes.

---

## Поток данных

```
App (session.rs)              Relay (pi_relay.py)           Файл на диске
    │                              │                            │
    ├─ load_session_messages(path) │                            │
    ├─ send_session_messages_request ──►  intercept ───────────►│
    │   {type:session_messages,    │  read_session_messages(path) │
    │    file:path, id:req-N}      │                            │◄── open + read .jsonl
    │                              │  response {command:         │
    │                              │    get_messages, ...}       │
    │◄─────────────────────────────┤  sendall(response+\n)       │
    │                              │                            │
    ├─ handle_get_messages_response │                            │
    │   parsed → session.messages  │                            │
```

Ключевой момент: `session_messages` — **relay-local команда**, relay обрабатывает её сам (читает .jsonl файл), НЕ перенаправляет PI.

---

## Лог-маркеры (app side — `session.rs`)

Все логи в `stderr` с префиксом `[pi-rpc @<ms>ms]`:

| Лог-маркер | Что означает |
|---|---|
| `load_session_messages: file='...' state=Connected loading_history=false` | ✅ Нормальный вызов, отправим запрос сразу |
| `load_session_messages: deferring request — state=... loading_history=true` | ⚠️ Запрос отложен — не Connected или уже грузим |
| `session_messages request: id=req-N file='...' loading_history=true` | ✅ Запрос отправлен |
| `← get_messages response received (json_len=N, loading_history→false)` | ✅ Ответ получен |
| `get_messages: parsed N messages, title='...'` | ✅ Сообщения распарсены |
| `⚠ get_messages: ZERO messages parsed` | ❌ Relay вернул пустой массив — файл пустой или не парсится |
| `⚠ get_messages: current_session is None` | ❌ Парсинг прошёл, но current_session = None — сообщения потеряны |
| `get_messages: no data field` | ❌ Ответ без `data` — malformed response от relay |
| `get_messages: no messages array` | ❌ В `data` нет массива `messages` |
| `Connection closed by relay (loading_history=true)` | ⚠️ Соединение упало во время загрузки — запрос потерян |
| `Read error: ... (loading_history=true)` | ⚠️ Ошибка чтения во время загрузки |
| `send_raw: stream is None, dropping command while loading_history=true` | ❌ Stream = None, команда молча выброшена |
| `reconnect (Disconnected→Connected): resending pending session load` | ✅ Reconnect + resend после обрыва |
| `get_messages response received BUT loading_history=false` | ⚠️ Stale response — игнорируется |

## Лог-маркеры (relay side — `pi_relay.py`)

| Лог-маркер | Что означает |
|---|---|
| `intercepting session_messages: file='...' id='...'` | ✅ Relay перехватил команду |
| `session_messages: file='...' size=N req_id='...'` | ✅ Начал чтение файла (размер = N bytes) |
| `session_messages: returning N messages for '...'` | ✅ Файл прочитан, N сообщений |
| `session_messages: ERROR reading file '...': ...` | ❌ Файл не найден / нет прав / ошибка чтения |
| `session_messages: response sent (N bytes)` | ✅ Ответ отправлен клиенту |
| `TCP client disconnected with N bytes unprocessed` | ⚠️ Клиент упал до получения ответа |
| `ERROR: sendall("init_sessions") raised BlockingIOError` | ❌ non-blocking send failed — клиент не получил сессии |

---

## Типичные failure modes

### 0. BlockingIOError при отправке init_sessions (non-blocking socket)

**Причина (FIXED в commit TBD):** В persistent mode `conn.setblocking(False)` вызывался ДО `_flush_leftover_and_scan()`, который содержит `scan_and_send_sessions()` → `sock.sendall()`. На non-blocking сокете `sendall()` бросает `BlockingIOError` при заполнении send buffer, ошибка ловилась общим `except Exception` и проглатывалась. Клиент никогда не получал `init_sessions` → "Loading session…" навсегда.

**Логи:**
```
[relay] Connection #1 from ...
[relay] Init from client: cwd=...
[relay] Sent N session entries for ...   ← этой строки НЕТ если ошибка
```

**Решение:** `conn.setblocking(True)` перед `_flush_leftover_and_scan()`, `conn.setblocking(False)` после. Тот же фикс применён в `relay_with_pty()` (default mode).

---

### 0b. BlockingIOError при отправке session_messages response (non-blocking socket)

**Причина (FIXED 2026-08-02):** В `_bridge_loop()` сокет находится в non-blocking режиме. `sock.sendall()` для больших ответов session_messages (>128KB, macOS TCP send buffer) бросал `BlockingIOError` при заполнении send buffer. Исключение выходило за пределы `except (json.JSONDecodeError, UnicodeDecodeError)` и ловилось внешним `except Exception`, который прекращал bridge loop. Клиент получал обрезанный ответ или потерю соединения → «Loading session…» навсегда.

**Симптомы:**
- Маленькие сессии (<300KB) работают нормально
- Большие сессии (>300KB, много tool calls) — «Loading session…»
- Другие проекты с маленькими сессиями работают
- Relay логирует: `[relay] Error: [Errno 35] Resource temporarily unavailable`

**Решение:** `sock.setblocking(True)` перед `sendall()`, `sock.setblocking(False)` после (в `finally`). Аналогично фиксу для `init_sessions` в failure mode 0.

---

### 1. Файл не существует / нет прав

**Причина:** session .jsonl файл был удалён или путь неверный.

**Логи:**
```
[relay] session_messages: file='/path/deleted.jsonl' size=None
[relay] session_messages: ERROR reading file '/path/deleted.jsonl': [Errno 2] No such file
```

**Решение:** Проверить что файл существует на Mac в `~/.pi/agent/sessions/`.

### 2. Relay не запущен / порт занят

**Причина:** App не может отправить команду relay.

**Логи:**
```
[pi-rpc @1234ms] load_session_messages: file='...' state=Error(...) loading_history=false
[pi-rpc @1234ms] load_session_messages: deferring request — state=Error(...) loading_history=false
... (reconnect loop, но запрос никогда не уйдёт)
```

**Решение:** `pi-relay-kill && pi-relay-up`

### 3. Соединение упало во время загрузки

**Причина:** WiFi разорвался, relay упал, или dispatcher перезапустил harness.

**Логи:**
```
[pi-rpc @1234ms] session_messages request: id=req-1 file='...'
[relay] intercepting session_messages: file='...' id='req-1'
[pi-rpc @1300ms] Connection closed by relay (loading_history=true, pending_load=...)
[pi-rpc @1500ms] reconnect (Disconnected→Connected): resending pending session load: file='...'
[pi-rpc @1502ms] session_messages request: id=req-2 file='...' loading_history=true
[relay] intercepting session_messages: file='...' id='req-2'
[pi-rpc @1520ms] ← get_messages response received (json_len=..., loading_history→false)
[pi-rpc @1520ms] get_messages: parsed N messages, title='...'
```

**Решение:** Обычно самовосстанавливается через reconnect. Если не восстанавливается — `pi-relay-kill && pi-relay-up`.

### 4. Relay вернул пустой ответ (0 messages)

**Причина:** Файл .jsonl есть, но не содержит `{"type":"message",...}` записей.

**Логи:**
```
[relay] session_messages: returning 0 messages for '...'
[pi-rpc @1234ms] ⚠ get_messages: ZERO messages parsed
```

**Решение:** Проверить содержимое .jsonl файла — возможно это `get_entries` формат, а не `get_messages`.

### 5. Large session (>1MB JSON) — таймаут парсинга

**Причина:** Очень большая сессия (1000+ сообщений), relay медленно читает файл или app медленно парсит.

**Логи:**
```
[relay] session_messages: file='...' size=3900000
[relay] session_messages: returning 1138 messages for '...'
[relay] session_messages: response sent (1770000 bytes)
... (длинная пауза)
[pi-rpc @5000ms] ← get_messages response received (json_len=1770000, loading_history→false)
```

**Решение:** Это нормально для больших сессий. Если пауза >10 сек — проблема в сети.

### 6. Stale response (loading_history=false, но пришёл get_messages)

**Причина:** Предыдущий запрос завершился (loading_history→false), но réponse с синхронной задержкой пришла позже.

**Логи:**
```
[pi-rpc @1234ms] ← get_messages response received BUT loading_history=false — ignoring (stale response?)
```

**Решение:** Не критично — игнорируется. Повторно откройте сессию.

---

## Быстрая диагностика

```bash
# 1. Проверить что relay запущен
lsof -i :9900 -P -n

# 2. Последние логи relay
# (если pi-relay-up запущен в терминале — смотрите туда)
# Или:
cat /tmp/dispatcher.log  # если pi-deploy запускал relay

# 3. Проверить что сессия существует
ls -la ~/.pi/agent/sessions/ | head -20

# 4. Протестировать session_messages вручную
echo '{"type":"session_messages","file":"/path/to/session.jsonl","id":"test"}' | nc -q1 127.0.0.1 9900

# 5. App логи (stderr) — при запуске из терминала
./stt-comparator/target/release/pi-link 2>&1 | grep "pi-rpc"
```

---

## Связанные wiki-страницы

- [[pi_link_architecture]] — dispatcher, harness, transport layer
- [[pi_rpc_protocol]] — PI RPC команды и события
- [[rpc_client_implementation]] — PiRpcClient internals
