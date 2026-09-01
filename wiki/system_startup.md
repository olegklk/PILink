---
title: System Startup
tags: [startup, runbook, aliases, deploy]
related: [[pi_link_architecture]], [[device_cheatsheet]], [[pi_rpc_protocol]]
---

# System Startup — Runbook

> Полные команды и алиасы для запуска системы PI Link.
> Топология: **App** (Mac или Anbernic) → **Dispatcher relay** (Mac, порт 9900) → **PI agent** (Mac, PTY).
>
> ⚠️ Архитектура сменилась с Python-реализации (`pi_relay.py` + `pi_dispatcher.py`) на **TypeScript-relay** (`_stage/relay-ts`), который выполняет роль dispatcher (control plane) и управляет per-project persistent harness-ами. Алиас `pi-relay-up` запускает именно TS-relay (`bun run src/index.ts --port 9900`). См. [[pi_link_architecture#dispatcher-control-plane]].

---

## 1. Dispatcher relay (control plane)

Dispatcher — JSONL control-сервер на порту 9900, управляющий per-project persistent harness-ами. В штатном режиме это **launchd-демон** `com.pilink.daemon` на базе **TypeScript-relay** (`_stage/relay-ts`), скомпилированного в один **self-contained бинарь** (`bun build --compile`). Демон стартует при логине пользователя автоматически и ждёт подключений от app — ручной запуск не нужен.

Установка/обслуживание демона:
```bash
cd /Users/olegkolokolov/Projects/PIAssistent/_stage/relay-ts
./install_daemon.sh install      # build + install + start LaunchAgent
./install_daemon.sh status       # состояние launchd
./install_daemon.sh restart      # перезапуск
./install_daemon.sh uninstall    # остановить + удалить LaunchAgent (бинарь остаётся)
./install_daemon.sh logs         # tail логов (~/.pi-link/logs/pi-link-daemon.out.log)
```

Алиас `pi-relay-up` (`bun run src/index.ts --port 9900` — тот же TypeScript-relay, что и демон) остаётся **dev-fallback** для разработки, когда демон выключен: запускает relay из исходников вместо установленного бинаря. Подробности про Python-dispatcher → [[dispatcher_relay]].

---

## 2. Запуск приложения на Mac (локальный тест)

```bash
cd /Users/olegkolokolov/Projects/PIAssistent

# Шаг 1: собрать (release)
cargo build --release --manifest-path stt-comparator/Cargo.toml
# → stt-comparator/target/release/pi-link  (~4.4 MB, Mach-O)

# Шаг 2: dispatcher relay.
#   Если демон установлен (launchd com.pilink.daemon), он уже слушает 9900 — этот шаг НЕ нужен.
#   Для разработки без демона: pi-relay-up

# Шаг 3: запустить PI Link (Terminal 2)
#   На Mac default PI_RPC_HOST=127.0.0.1 — уже правильный, env не нужен
./stt-comparator/target/release/pi-link

# Или с Anbernic-легендой hint bar/клавиш:
PI_LINK_PLATFORM=anbernic ./stt-comparator/target/release/pi-link
```

`PI_RPC_HOST` определяется автоматически по платформе (`platform::current()`):
- **Mac** → `127.0.0.1` (relay/dispatcher локально)
- **Anbernic** → `192.168.1.2` (Mac IP в сети)

Env var всегда имеет приоритет. `PI_RPC_PORT` default `9900` (обе платформы).

Алиаса для запуска app на Mac нет — используется прямой вызов бинаря.
Сборка: ~70 сек с нуля, ~5 сек инкрементальная.

---

## 2a. Отладка в VSCode (CodeLLDB)

> Требует расширение **CodeLLDB** (Vadim Macagon). `.vscode/launch.json` и `.vscode/tasks.json` лежат в `stt-comparator/`.

### Конфигурации для отладки (F5)

| Конфигурация | Описание |
|---|---|
| `Debug: pi-link` | Отладка основного GUI-приложения |
| `Debug: md_dump` | Отладка утилиты парсинга markdown |
| `Debug: repro_shift` | Отладка репро UI-бага |
| `Test: pi-link` | Отладка юнит-тестов pi-link |
| `Test: md_dump` | Отладка юнит-тестов md_dump |
| `Test: repro_shift` | Отладка юнит-тестов repro_shift |

Каждая конфигурация использует блок `"cargo"` — CodeLLDB сам выполняет `cargo build` с debug-символами и находит бинарь в `target/debug/`. Поле `sourceLanguages: ["rust"]` помогает мапить исходники.

### Задачи сборки (Tasks)

- **`Cmd+Shift+B`** → `cargo build` (debug, default)
- **`Cmd+Shift+P` → `Tasks: Run Task`**:
  - `Cargo: build (debug)` — сборка с debug-символами
  - `Cargo: build (release)` — оптимизированный билд
  - `Cargo: run pi-link` — запуск GUI без дебаггера
  - `Cargo: run md_dump` — запуск утилиты
  - `Cargo: test` — все тесты
  - `Cargo: test (single thread)` — тесты последовательно (удобно для дебага)
  - `Cargo: check` — быстрая проверка типов без компиляции
  - `Cargo: clean` — очистка build-артефактов

> ⚠️ VSCode должен быть открыт на папке `stt-comparator/` (корень Cargo-проекта),
> иначе `${workspaceFolder}` будет указывать на родительскую директорию.
> Аргументы: добавить в `"args"` в launch.json, например `"args": ["/path/to/some.md"]`.

---

## 3. Деплой на Anbernic (cross-compile + scp + restart)

Требует: `cargo-zigbuild`, Rust target `aarch64-unknown-linux-gnu`, SSH-ключ `~/.ssh/id_ed25519_anbernic`.

### Полная команда (ручной деплой)

```bash
cd /Users/olegkolokolov/Projects/PIAssistent

# 1. Cross-compile для Anbernic (aarch64)
cargo zigbuild --release --target aarch64-unknown-linux-gnu --manifest-path stt-comparator/Cargo.toml
# → stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link  (~8.2 MB, stripped)

# 2. Узнать Mac IP (для PI-Link.sh)
MAC_IP=$(ipconfig getifaddr en0)
echo "Mac IP: $MAC_IP"

# 3. Убить старый relay на Mac + старый app на Anbernic, бэкап бинаря
kill -9 $(lsof -t -i :9900) 2>/dev/null
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 \
  "killall pi-link.aarch64 2>/dev/null; cp /roms/ports/pilink/pi-link.aarch64 /roms/ports/pilink/pi-link.aarch64.bak 2>/dev/null"

# 4. Залить бинарь + все порт-файлы (gptk, port.json, README, gameinfo, gamelist, screenshot)
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@192.168.1.209:/roms/ports/pilink/pi-link.aarch64
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/port/PI-Link.sh root@192.168.1.209:/roms/ports/PI-Link.sh
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/port/pilink.gptk root@192.168.1.209:/roms/ports/pilink/
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/port/port.json stt-comparator/port/README.md \
    stt-comparator/port/gameinfo.xml stt-comparator/port/gamelist.xml \
    stt-comparator/port/screenshot.png \
    root@192.168.1.209:/roms/ports/pilink/

# 5. Обновить IP + cover.png + перезапуск ES
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "
OLD=\$(grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
sed -i \"s/\$OLD/$MAC_IP/\" /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
chmod +x /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh
# ES показывает cover.png (не screenshot.png) — синхронизируем
cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
# Перезапуск ES чтобы подхватил обновлённые метаданные (сервис называется essway, не emulationstation!)
systemctl restart essway
"
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh** (делается в шаге 5).
💡 **Достаточно обновить 2 реальных файла** — `/storage/roms/ports/PI-Link.sh` и `/storage/roms/ports/pilink/PI-Link.sh`. Все остальные "копии" — hardlinks (один inode), обновляются автоматически. `/roms` — симлинк на `/storage/roms`.

### Функция `pi-deploy` (авто-выбор USB/WiFi)

Функция `pi-deploy` автоматизирует cross-compile, загрузку бинаря и порт-файлов на Anbernic с авто-детектом транспорта (USB CDC-NCM → WiFi fallback) и запуском dispatcher в конце. Полный код функции и альтернатива ручного USB-деплоя → [[pi_deploy_function]].

---

## 4. Вспомогательные алиасы

### `pi-relay-kill` — освободить порт 9900

```bash
alias pi-relay-kill='kill -9 $(lsof -t -i :9900) 2>/dev/null && sleep 1 && echo "Port 9900 freed"'
```

Использовать при «Address already in use» или зависшем relay (CLOSE_WAIT в `lsof -i :9900`).

### Запуск app на Anbernic

На устройстве: через EmulationStation → Ports → PI Link → кнопка A,
или из SSH: `/storage/roms/ports/pilink/PI-Link.sh` (см. [[device_cheatsheet]]).

---

## 5. Переменные окружения (кратко)

| Var | Mac default | Anbernic default | Описание |
|---|---|---|---|
| `PI_RPC_HOST` | `127.0.0.1` | `192.168.1.2` | Хост dispatcher/relay (по платформе) |
| `PI_RPC_PORT` | `9900` | `9900` | Порт TCP |
| `PI_LINK_PLATFORM` | — (auto: mac) | — (auto: anbernic) | Принуд. платформа для hint bar/клавиш |

Подробнее: [[device_cheatsheet#переменные-окружения-pi-link]].

---

## 6. Типовой порядок запуска и диагностика

Порядок запуска (dispatcher → app → harness) и типовые ошибки → [[dispatcher_relay#типовой-порядок-запуска-системы]].

## 7. Примечания

- `pi_relay.py` — исходный PTY relay (один PI на клиента, или persistent). Всё ещё используется dispatcher-ом как per-project harness. Полная команда: `python3 _stage/relay/pi_relay.py --port 9900 [--persistent] [--cwd <dir>] [--bind 0.0.0.0] [--pi-cmd "pi --mode rpc -c"] [--debug]`. Прямой запуск без dispatcher = legacy-режим (один проект, без переключения).
- `pi_relay_persistent.py` — отдельный persistent-relay для экспериментов (см. [[pi_link_architecture#режимы-relay]]).
- Dispatcher spawn-ит harness с `pi_relay.py --persistent` автоматически — вручную `pi_relay.py` запускать обычно не нужно.

## Связанные wiki-страницы

- [[dispatcher_relay]] — dispatcher control plane, порядок запуска, диагностика
- [[pi_deploy_function]] — функция pi-deploy (авто-выбор USB/WiFi)
- [[pi_link_architecture]] — архитектура, dispatcher, harness registry
- [[device_cheatsheet]] — устройство, SSH, деплой-детали, переменные окружения
- [[pi_rpc_protocol]] — протокол PI → dispatcher → relay
- [[rpc_client_implementation]] — `PiRpcClient.connect_by_cwd`
