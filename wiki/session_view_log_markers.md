---
title: SessionView Log Markers
tags: [debug, session, logging, relay]
related: [[session_view_debug]], [[session_view_failure_modes]]
---

# SessionView — Лог-маркеры

> Справочник всех лог-маркеров, которые появляются при загрузке сообщений сессии.
> Используйте для быстрой идентификации проблемы — найдите маркер в логе и сверьтесь с описанием.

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

---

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

## Связанные wiki-страницы

- [[session_view_debug]] — общий справочник: поток данных, быстрая диагностика
- [[session_view_failure_modes]] — каталог типичных failure modes с причинами и решениями
- [[rpc_client_implementation]] — PiRpcClient internals
