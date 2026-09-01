---
title: PI Link Architecture
tags: [architecture, overview]
related: [[pi_rpc_protocol]], [[anbernic_setup]], [[tasks]]
---

# PI Link Architecture

> PI Link — полноэкранное Rust+egui приложение на Anbernic RG35XX Pro (ROCKNIX, aarch64) для голосового взаимодействия с PI агентом.

## Архитектура (актуальна на 2026-07-23)

### Модули

```
stt-comparator/src/
├── main.rs        33   — точка входа, eframe run_native
├── app.rs         ~570  — App struct, Mode enum, state machine, key dispatch, диалоги
├── theme.rs       ~80   — цвета (BG, PANEL_BG, ACCENT_*), шрифты, frame helpers
├── stt.rs         620  — SttEngine: sherpa-onnx WS + arecord + streaming recognition
├── voice_input.rs 268  — VoiceInput: переиспользуемый компонент голосового ввода
├── session.rs     ~900  — Session, Model, TokenUsage, PiRpcClient (real JSONL over TCP)
└── dashboard.rs   ~280  — Dashboard с фокусируемыми секциями
```

### Режимы (Mode enum в app.rs)

| Режим | Описание | Активация | Выход |
|---|---|---|---|
| Dashboard | Главный экран | По умолчанию | B = exit app |
| NewSession | Голосовой/текстовый ввод запроса | A на «+» | X=send, B=draft |
| SessionView | Просмотр сессии | A на Last Session | B = dashboard |
| ModelSelector | Выбор модели | A на model name в шапке | A=select, B=back |

### Ключевые типы

- **`PiRpcClient`** (session.rs): TCP JSONL клиент к PI daemon через [[pi_rpc_protocol]]
  - Состояния: `Disconnected → Connecting → Connected → Error`
  - Авто-handshake: при connect отправляет `get_state` + `get_available_models`
  - Авто-переподключение при разрыве
- **`Session`**: id, title, status (Working/WaitingUserInput/Done), messages
- **`Model`**: provider + model, display_name() = "{provider}/{model}"
- **`TokenUsage`**: used, limit (u64), cost_usd (f64)
- **`VoiceInput`** (voice_input.rs): owns SttEngine, text_buffer (строка), born (warmup guard), scroll state
- **`SttEngine`** (stt.rs): spawn_server(), start_listening(), stop_listening(), flush_text(), kill_server()

### Управление (gptokeyb → клавиши)

| Кнопка | Клавиша | Действие |
|---|---|---|
| A | Enter | Активировать фокус / Start-Stop / Select |
| B | Esc | Назад / Exit app |
| X | X | Send (NewSession) |
| Y | Backspace | Clear (с диалогом подтверждения) |
| ⇅ / Sticks | Up/Down | Навигация / Scroll |
| L2/R2 | PgUp/PgDn | Page scroll в SessionView |

### Цветовая схема (theme.rs)

- Background: `(18, 20, 28)` тёмный
- Session statuses: Working = синий `(59,130,246)`, Waiting = пурпурный `(168,85,247)`, Done = зелёный `(34,197,94)`
- Focus highlight: `ACCENT_YELLOW` `(251,191,36)`
- New Section button: `STATUS_WORKING` синий

### Устройство и доступ

- **Anbernic RG35XX Pro**, ROCKNIX, Allwinner H700, aarch64
- **WiFi:** `192.168.1.209` (USB-gadget занят микрофоном при STT)
- **SSH:** `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209`
- **Порт:** `/storage/roms/ports/pilink/`, launch `PI-Link.sh`
- **Сборка:** `cargo zigbuild --release --target aarch64-unknown-linux-gnu`
- **Stage:** `_stage/pilink/pi-link.aarch64`

### Ключевые грабли

- НЕ делать `systemctl restart essway` — ломает Sway DRM
- Warmup guard 3 сек (защита от gptokeyb в начале)
- `--key=value` одним аргументом для sherpa-onnx
- grim (скриншот) требует `XDG_RUNTIME_DIR=/var/run/0-runtime-dir`
- PI agent требует PTY — обычный pipe stdin не работает ([[pi_rpc_protocol#^transport]])

### Транспорт данных (PI Link → PI daemon)

```
┌─────────────┐     TCP 9900     ┌───────────┐    stdin/stdout    ┌──────────┐
│  PI Link     │ ◄─────────────► │ pi_relay  │ ◄─────────────────► │ PI agent │
│ (Anbernic)   │    JSONL        │ (Mac PTY) │    JSONL            │ --rpc    │
└─────────────┘                  └───────────┘                    └──────────┘
```

- Relay: `_stage/relay/pi_relay.py` (Python PTY relay на Mac)
- PI Link: `PiRpcClient` в `session.rs` (Rust TCP клиент)
- Конфиг: `PI_RPC_HOST` (default: `192.168.1.2`), `PI_RPC_PORT` (default: `9900`)

### Режимы relay (pi_relay.py)

Relay разбит на примитивы `_spawn_pi` / `_flush_leftover_and_scan` / `_bridge_loop` / `_reap_pi`, используемые обоими режимами:

| Режим | Флаг | Поведение |
|---|---|---|
| **Default** (по умолчанию) | — | Один PI на клиента. На disconnect клиента PI убивается (`_reap_pi`), relay возвращается в `accept()`. Переключение проекта = restart PI. |
| **Persistent** | `--persistent --cwd <dir>` | PI спавнится **один раз** и живёт между клиентами. На disconnect клиента relay возвращается в `accept()` **не убивая PI**; простаивающий stdout PI дренируется (`_drain_pty`). Переключение проекта = переподключение к тёплому harness. |

**Проверено (эксперимент, 2026-07-29):** в persistent-режиме `get_state.sessionFile` **одинаков до/после реконнекта** и после `follow_up` → `pi --mode rpc` сохраняет живую сессию, пока PTY-bridge не убивает процесс. Это база для multi-harness дизайна (один тёплый harness на проект).

Экспериментальные файлы: `_stage/relay/pi_relay_persistent.py` (отдельный persistent-relay для теста), `_stage/relay/reconnect_probe.py` (probe: get_state до/после дисконнекта).

### Multi-harness (app-сторона)

Один тёплый harness = один persistent relay + PI на проект. Переключение проекта = reattach к запущенному harness (мгновенно) или spawn нового.

#### Dispatcher (control plane)

Единый процесс-диспетчер управляет всеми per-project harness-ами. **Реализован как launchd-демон** (`com.pilink.daemon`): TypeScript-relay (`_stage/relay-ts`) скомпилирован в один self-contained бинарь (`bun build --compile`) и стартует автоматически при логине на Mac (см. [[system_startup#1-dispatcher-relay-control-plane]]). Для разработки доступен ручной запуск Python-варианта: `python3 _stage/relay/pi_dispatcher.py --port 9900`. App на обоих платформах коннектится к нему на `PI_RPC_HOST:9900` сразу при старте.

- **`pi_dispatcher.py`** — JSONL control-сервер. Команды: `harness_request{cwd}` → гарантирует что harness запущен (spawn `pi_relay.py --persistent` если надо), отвечает `harness_info{port,status,pid}`; `harness_stop`, `harness_status`, `harness_list`, `ping`. Хранит per-cwd `{port,pid,proc}`, prune-ит dead, на SIGTERM убивает все.
- App получает порт и подключается к `<PI_RPC_HOST>:<port>` для RPC (streaming). На Mac `PI_RPC_HOST=127.0.0.1`, на Anbernic `=192.168.1.2` — один и тот же код.

#### App-сторона

- **`harness_registry.rs`** — discovery-слой (только для fallback/локального spawn). Registry: `~/.pi/agent/harnesses/<sanitized-cwd>.json` (`{cwd, port, pid, pi_pid, started_at, last_ping}`). `is_harness_running(cwd)` жив, только если pid жив **И** порт слушает (защита от pid-reuse и stale-записей → stale-запись удаляется). `free_port()`, `pid_alive` (`kill -0`), `port_listening`. Hand-rolled JSON (без serde).
- **`PiRpcClient` (session.rs)**:
  - `connect_by_cwd(cwd)` — точка входа переключения проекта. Спрашивает dispatcher (`harness_request`) → получает порт → подключается к `<dispatcher_host>:<port>` для RPC. **Dispatcher обязателен**: если недоступен → `RpcState::Error("PI dispatcher not running …")`, **ничего не spawn-ится локально**. `config.host/port` → порт harness → `poll()` реконнектит к harness.
  - `dispatcher_rpc(cmd)` — one-shot JSONL запрос к dispatcher (`dispatcher_host:dispatcher_port`, snapshot исходного `PI_RPC_HOST:PI_RPC_PORT`). `dispatcher_harness_list()` — все статусы одним запросом.
  - `stop_harness(cwd)` — `harness_stop` через dispatcher.
  - `harness_status(cwd)` — статус через dispatcher.
  - `poll()` авто-коннект **гейтится** `project_path.is_some()`.
- **UI (app.rs)**: project selector показывает ● (зелёный, harness работает) / ○ (серый) перед каждой строкой — статусы кэшируются из `dispatcher_harness_list` (throttle ~1.5с). Если dispatcher недоступен — красный баннер «✗ PI dispatcher not running — start it on the host: python3 _stage/relay/pi_dispatcher.py --port N». Выбор проекта → `connect_by_cwd`. Хидер показывает `exit:stop`/`exit:keep`.
- **Lifecycle**: `stop_harness_on_exit: bool` (default true) в `ProjectConfig` (`~/.pi-link/config.json`). Tab в project selector = toggle. B/Esc (выход) → если toggle on, `dispatcher_harness_list` + `stop_harness` для каждого harness-а (через dispatcher). Y в project selector = `stop_harness` для проекта под курсором.
- **Hint bar** (`hint_project()`): Navigate / Select / Stop(Y) / ExitTgl(Tab) / Back.
- **Тест** (`connect_by_cwd_errors_when_dispatcher_unreachable`): без dispatcher `connect_by_cwd` ставит `Error("dispatcher not running")` и не подключается.

### git

- Ветка: `develop`
- Remote: `origin/main`

## Связанные страницы

- [[pi_rpc_protocol]] — протокол PI RPC
- [[anbernic_setup]] — настройка Anbernic устройства
- [[stt_setup]] — настройка sherpa-onnx STT
- [[tasks]] — задачи проекта
