---
title: Session View Debug
tags: [debug, session, session_messages, loading]
related: [[pi_link_architecture]], [[pi_rpc_protocol]], [[rpc_client_implementation]]
---

# Session View — Диагностика «Loading session…»

> При открытии страницы сессии (SessionView) иногда вместо сообщений висит «Loading session…».
> Эта страница — навигатор: поток данных, быстрая диагностика, ссылки на детали.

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

## Лог-маркеры

Полные таблицы лог-маркеров (app side — `session.rs` + relay side — `pi_relay.py`) вынесены в отдельную страницу: [[session_view_log_markers]].

---

## Типичные failure modes

8 failure modes (0, 0b, 1–7) — от BlockingIOError на non-blocking сокете до stale responses и блокировки `loading_history`. Каждый содержит причину, характерные логи и решение. Полный каталог: [[session_view_failure_modes]].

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

- [[session_view_log_markers]] — полные таблицы лог-маркеров (app + relay)
- [[session_view_failure_modes]] — каталог типичных failure modes
- [[pi_link_architecture]] — dispatcher, harness, transport layer
- [[pi_rpc_protocol]] — PI RPC команды и события
- [[rpc_client_implementation]] — PiRpcClient internals
