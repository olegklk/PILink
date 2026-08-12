---
title: SessionView Failure Modes
tags: [debug, session, failure-modes, loading]
related: [[session_view_debug]], [[rpc_client_implementation]]
---

# SessionView — Типичные failure modes

> Каталог всех известных сценариев, при которых SessionView зависает на «Loading session…».
> Каждый failure mode содержит причину, характерные логи и решение.

---

## 0. BlockingIOError при отправке init_sessions (non-blocking socket)

**Причина (FIXED в commit TBD):** В persistent mode `conn.setblocking(False)` вызывался ДО `_flush_leftover_and_scan()`, который содержит `scan_and_send_sessions()` → `sock.sendall()`. На non-blocking сокете `sendall()` бросает `BlockingIOError` при заполнении send buffer, ошибка ловилась общим `except Exception` и проглатывалась. Клиент никогда не получал `init_sessions` → "Loading session…" навсегда.

**Логи:**
```
[relay] Connection #1 from ...
[relay] Init from client: cwd=...
[relay] Sent N session entries for ...   ← этой строки НЕТ если ошибка
```

**Решение:** `conn.setblocking(True)` перед `_flush_leftover_and_scan()`, `conn.setblocking(False)` после. Тот же фикс применён в `relay_with_pty()` (default mode).

---

## 0b. BlockingIOError при отправке session_messages response (non-blocking socket)

**Причина (FIXED 2026-08-02):** В `_bridge_loop()` сокет находится в non-blocking режиме. `sock.sendall()` для больших ответов session_messages (>128KB, macOS TCP send buffer) бросал `BlockingIOError` при заполнении send buffer. Исключение выходило за пределы `except (json.JSONDecodeError, UnicodeDecodeError)` и ловился внешним `except Exception`, который прекращал bridge loop. Клиент получал обрезанный ответ или потерю соединения → «Loading session…» навсегда.

**Симптомы:**
- Маленькие сессии (<300KB) работают нормально
- Большие сессии (>300KB, много tool calls) — «Loading session…»
- Другие проекты с маленькими сессиями работают
- Relay логирует: `[relay] Error: [Errno 35] Resource temporarily unavailable`

**Решение:** `sock.setblocking(True)` перед `sendall()`, `sock.setblocking(False)` после (в `finally`). Аналогично фиксу для `init_sessions` в failure mode 0.

---

## 1. Файл не существует / нет прав

**Причина:** session .jsonl файл был удалён или путь неверный.

**Логи:**
```
[relay] session_messages: file='/path/deleted.jsonl' size=None
[relay] session_messages: ERROR reading file '/path/deleted.jsonl': [Errno 2] No such file
```

**Решение:** Проверить что файл существует на Mac в `~/.pi/agent/sessions/`.

---

## 2. Relay не запущен / порт занят

**Причина:** App не может отправить команду relay.

**Логи:**
```
[pi-rpc @1234ms] load_session_messages: file='...' state=Error(...) loading_history=false
[pi-rpc @1234ms] load_session_messages: deferring request — state=Error(...) loading_history=false
... (reconnect loop, но запрос никогда не уйдёт)
```

**Решение:** `pi-relay-kill && pi-relay-up`

---

## 3. Соединение упало во время загрузки

**Причина:** WiFi разорвался, relay упал, или dispatcher перезапустил harness.

**Логи:**
```
[pi-rpc @1234ms] session_messages request: id=req-1 file='...'
[relay] intercepting session_messages: file='...' id='req-1'
[pi-rpc @1300ms] Connection closed by relay (loading_history=true, pending_load=...)
[pi-rpc @1500ms] reconnect (Disconnected→Connected): resending pending session load: file='...'
[pi-rpc @1500ms] session_messages request: id=req-2 file='...' loading_history=true
[relay] intercepting session_messages: file='...' id='req-2'
[pi-rpc @1520ms] ← get_messages response received (json_len=..., loading_history→false)
[pi-rpc @1520ms] get_messages: parsed N messages, title='...'
```

**Решение:** Обычно самовосстанавливается через reconnect. Если не восстанавливается — `pi-relay-kill && pi-relay-up`.

---

## 4. Relay вернул пустой ответ (0 messages)

**Причина:** Файл .jsonl есть, но не содержит `{"type":"message",...}` записей.

**Логи:**
```
[relay] session_messages: returning 0 messages for '...'
[pi-rpc @1234ms] ⚠ get_messages: ZERO messages parsed
```

**Решение:** Проверить содержимое .jsonl файла — возможно это `get_entries` формат, а не `get_messages`.

---

## 5. Large session (>1MB JSON) — таймаут парсинга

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

---

## 6. Stale response (loading_history=false, но пришёл get_messages)

**Причина:** Предыдущий запрос завершился (loading_history→false), но réponse с синхронной задержкой пришла позже.

**Логи:**
```
[pi-rpc @1234ms] ← get_messages response received BUT loading_history=false — ignoring (stale response?)
```

**Решение:** Не критично — игнорируется. Повторно откройте сессию.

---

## 7. loading_history=true блокирует повторную отправку после reconnect

**Причина (FIXED 2026-08-09):** В `load_session_messages()` проверка `!self.loading_history` предотвращала отправку `session_messages` запроса при reconnect. Если предыдущая загрузка не завершилась (ответ не пришёл, соединение упало), `loading_history` оставался `true` навсегда. При reconnect вызывался `load_session_messages(&file)` → `send_session_messages_request()` не вызывался → "Loading session…" навсегда.

**Логи:**
```
[pi-rpc @1234ms] session_messages request: id=req-1 file='...'
[pi-rpc @1300ms] Connection closed by relay (loading_history=true, pending_load=...)
[pi-rpc @1500ms] reconnect (Disconnected→Connected): resending load_session_messages: file='...'
[pi-rpc @1500ms] load_session_messages (view): file='...' state=Connected
← запрос НЕ отправляется (loading_history=true блокирует)
```

**Решение:** Убрана проверка `!self.loading_history` из условия отправки в `load_session_messages()`. Теперь запрос отправляется всегда при `state == Connected`. Stale responses от предыдущих загрузок игнорируются (loading_history уже false к моменту их прихода).

---

## Связанные wiki-страницы

- [[session_view_debug]] — общий справочник: поток данных, быстрая диагностика
- [[session_view_log_markers]] — полная таблица лог-маркеров (app + relay)
- [[rpc_client_implementation]] — PiRpcClient internals (loading_history, reconnect logic)
- [[pi_rpc_protocol]] — PI RPC команды и события
