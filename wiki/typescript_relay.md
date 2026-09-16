---
title: TypeScript Relay (PI SDK)
tags: [relay, typescript, sdk, architecture]
related: [[pi_link_architecture]], [[pi_rpc_protocol]], [[system_startup]], [[dispatcher_relay]]
---

# TypeScript Relay — PI SDK Replacement

> Замена Python relay (`pi_relay.py` + `pi_dispatcher.py`) на TypeScript реализацию
> с использованием PI SDK (`@earendil-works/pi-coding-agent`).
>
> Расположение: `_stage/relay-ts/`

## Зачем

| Проблема Python relay | Решение TypeScript SDK |
|---|---|
| PTY + subprocess (fork/exec) | `createAgentSession()` — in-process, без PTY |
| `BlockingIOError` на non-blocking socket | Нет socket bridge — нет bug class |
| Process management (kill, respawn, stale PIDs) | Нет дочерних процессов |
| JSONL parsing over stdin/stdout | `session.subscribe(event => ...)` — типизированные события |
| `session_messages` intercept (read .jsonl files) | `SessionManager` — нативный API |
| Python dependency | TypeScript, одна экосистема с PI |

## Архитектура

```
Anbernic ──TCP──► Dispatcher (port 9900)       ← src/index.ts
  │                  │
  │  harness_request │  → создаёт Harness (AgentSession + TCP server)
  │  ◄── port N      │
  │                  │
  └──TCP──► Harness (port N)                    ← src/harness.ts
               │
               ├─ AgentSession (in-process PI agent)
               ├─ SessionManager (нативный доступ к .jsonl)
               └─ ModelRuntime (реестр моделей)
```

Один процесс = dispatcher + все harness-ы. Никаких subprocess/PTY.

## Запуск

```bash
cd _stage/relay-ts
bun install          # первый раз
bun run src/index.ts --port 9900

# Или в dev-режиме (auto-reload):
bun run --watch src/index.ts
```

Алиас `pi-relay-up` в `~/.zshrc` уже запускает этот TS relay (`bun run src/index.ts --port 9900`) — отдельный алиас не нужен. Тот же relay можно установить как launchd-демон (`com.pilink.daemon`, self-contained бинарь) через `install_daemon.sh` — см. [[system_startup]].

## Протокол

100% совместим с Rust `PiRpcClient`. Те же команды, события, JSONL формат.

### Команды dispatcher (порт 9900)

Те же что и у Python dispatcher: `ping`, `harness_request`, `harness_stop`,
`harness_list`, `path_validate`, `project_dirs`.

### Команды harness (динамический порт)

Все стандартные PI RPC команды: `get_state`, `get_available_models`, `prompt`,
`follow_up`, `steer`, `set_model`, `cycle_thinking_level`, `get_messages`,
`session_messages`, `abort`, и т.д.

### Отличия от Python relay

| Аспект | Python relay | TypeScript relay |
|---|---|---|
| `init` команда | Spawn PI subprocess | Already spawned at start() |
| `init_sessions` | Read .jsonl files | Scan session subdirectories |
| `session_messages` | Intercept + read file | Read file directly (same approach) |
| Events | Forward stdout JSONL | `session.subscribe()` callback |
| Model switching | Forward to PI stdin | `session.setModel()` direct API |

## Автообнаружение демона (2026-09-02)

Приложение на Anbernic находит демон автоматически, без захардкоженного IP
(раньше ломалось при смене роутера — IP был запечён в `PI-Link.sh`/`platform.rs`).
Два механизма, порядок: **mDNS → reverse UDP → `PI_RPC_HOST`/default**.

| Механизм | Как работает | Где |
|---|---|---|
| **mDNS** `_pilink._tcp.local.` | демон рекламирует через системный Bonjour `dns-sd`; app резолвит крейтом `mdns-sd` | daemon: `index.ts` `startMdnsAdvertising()`; app: `discovery.rs` `discover_mdns` |
| **Reverse UDP** порт 4900 | app шлёт broadcast `PILINK_DISCOVERY_REQ`; демон отвечает `PILINK_DISPATCHER <port>`, адрес берётся из source reply | daemon: `index.ts` `startUdpDiscovery()`; app: `discovery.rs` `discover_udp` |

`PI_RPC_HOST` (в т.ч. запечённый в `PI-Link.sh`) — **только fallback**, если ни
один механизм не нашёл демона. Фоновый поиск стартует в `PiRpcClient::new()`
(не блокирует UI), результат кешируется process-wide; `apply_discovery()` в
`connect_by_cwd` применяет найденный host.

> ⚠️ **macOS-грабли:** raw-mDNS-респондер `bonjour-service` НЕ отвечает на QUERY
> от чужих хостов (mDNSResponder владеет 5353). Поэтому на macOS демон
> регистрируется через `/usr/bin/dns-sd -R "PI Link Dispatcher" _pilink._tcp
> local <port>` (системный API). Путь именно `/usr/bin/dns-sd`. На non-macOS —
> fallback на `bonjour-service`. См. [[../wiki/log]] 2026-09-02.

## Файлы

```
_stage/relay-ts/
├── package.json
├── tsconfig.json
├── README.md
└── src/
    ├── index.ts     — Dispatcher TCP server (~180 строк)
    ├── harness.ts   — Per-project AgentSession + TCP (~350 строк)
    └── types.ts     — Protocol type definitions (~50 строк)
```

## Статус

**Прототип работает** (2026-08-11). Протестировано:
- ✅ Dispatcher: ping, path_validate, project_dirs, harness_request/stop/list
- ✅ Harness: init, get_state (возвращает модель, thinkingLevel, sessionFile)
- ✅ init_sessions: сканирует поддиректории `~/.pi/agent/sessions/`
- ✅ Graceful shutdown (SIGINT/SIGTERM → stop all harnesses)

### Исправленные баги

1. **Harness binding** (2026-08-13): `harness.ts` привязывался к `127.0.0.1` (localhost only),
   из-за чего harness был недоступен с Anbernic по сети. Исправлено на `0.0.0.0`.
   Симптом: app на устройстве подключался к dispatcher (порт 9900), получал `harness_info`
   с портом harness-а, но не мог подключиться к harness-у (TCP connection refused/timed out).
2. **`new_session` — заглушка** (2026-09-16, fix `0df7248`): кейс был `TODO: implement session
   creation` — отвечал `success` БЕЗ создания сессии. Все диктованные «новые сессии» дописывались
   в один длинноживущий harness session (Symptom: «создаётся продолжение/ветвление последней
   сессии, а не новая»). Фикс: `handleNewSession()` — abort + dispose текущей AgentSession →
   `createSession()` (новый `SessionManager.create`) → перенос model/thinking → ре-bind extension UI.
   Ответ несёт `{previousSessionFile, sessionFile}`. Требуется **пересборка демона**
   (`install_daemon.sh install`).
3. **Аудит relay-ts** (2026-09-16, fix `65492f7`), всё протестировано через harness:
   - **`set_model` был сломан полностью**: деструктурировал несуществующий экспорт `getModel`
     из `pi-ai` → TypeError на каждый вызов (в логах демона все `set_model` — с `error`).
     Фикс: `this.modelRuntime.getModel(provider, modelId)` (ModelRuntime implements Models).
   - **`switch_session` реализован**: `handleSwitchSession()` — `SessionManager.open(sessionPath)`,
     замена AgentSession, ответ `{cancelled, sessionFile}`; Rust-клиент после ответа сам шлёт
     `get_messages` + `get_session_stats`. Раньше — `Unknown command`.
   - **prompt при isStreaming** раньше кидал «Agent is already processing» и сообщение
     терялось (клиент уже получил success:true) — теперь очередь через
     `streamingBehavior: "followUp"`.
   - `get_available_thinking_levels`: пер-модельный список через pi-ai
     `getSupportedThinkingLevels(model)`, fallback на полную лестницу.
   - `get_state.isCompacting`: реальное значение вместо hardcode `false`.
   - tsc `--noEmit` по relay-ts теперь **чистый** (было 6 старых ошибок).

### Не протестировано с Rust app

Следующий шаг: запустить PI Link (Rust app) с TS relay вместо Python relay
и проверить полный flow:
1. Project Selector → harness_request → connect
2. Dashboard → get_state + get_available_models
3. NewSession → prompt → streaming events
4. SessionView → session_messages → render
5. Model switching → set_model / cycle_thinking_level

### Потенциальные проблемы

1. **Event format**: SDK может генерировать события в slightly другом формате
   чем PI subprocess stdout. Нужно проверить что Rust app парсит их корректно.
2. **session_messages**: текущая реализация читает .jsonl файлы напрямую
   (как и Python relay). Можно улучшить через `SessionManager.getEntries()`.
3. **Model switching**: `session.setModel()` требует `Model` object,
   а не просто provider+id. Нужен lookup через `getModel()`.
4. **get_available_thinking_levels**: пока возвращает все уровни хардкодом.
   SDK не экспортирует per-model thinking support check.

## Связанные wiki-страницы

- [[pi_link_architecture]] — общая архитектура PI Link
- [[dispatcher_relay]] — Python dispatcher (предыдущая версия)
- [[pi_rpc_protocol]] — протокол PI RPC
- [[system_startup]] — запуск системы
