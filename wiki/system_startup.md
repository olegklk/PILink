---
title: System Startup
tags: [startup, runbook, aliases, deploy]
related: [[pi_link_architecture]], [[device_cheatsheet]], [[pi_rpc_protocol]]
---

# System Startup — Runbook

> Полные команды и алиасы для запуска системы PI Link.
> Топология: **App** (Mac или Anbernic) → **Dispatcher relay** (Mac, порт 9900) → **PI agent** (Mac, PTY).
>
> ⚠️ Архитектура сменилась с «голого» `pi_relay.py` на **dispatcher** (`pi_dispatcher.py`), который управляет per-project persistent harness-ами. Алиас `pi-relay-up` обновлён вручную — теперь он запускает dispatcher, а не старый relay. См. [[pi_link_architecture#dispatcher-control-plane]].

---

## 1. Dispatcher relay (control plane) — запуск на Mac

Dispatcher — единый JSONL control-сервер, управляющий per-project persistent harness-ами.
App на обеих платформах коннектится к нему на `PI_RPC_HOST:9900` сразу при старте.
Без dispatcher → app показывает красный баннер «✗ PI dispatcher not running».

**⚠️ Dispatcher обязателен** — если недоступен, app не spawn-ит ничего локально,
а ставит `RpcState::Error("PI dispatcher not running …")`.

### Полная команда

```bash
PYTHONUNBUFFERED=1 python3 /Users/olegkolokolov/Projects/PIAssistent/_stage/relay/pi_dispatcher.py --port 9900
```

Параметры `pi_dispatcher.py` (argparse):

| Флаг | Default | Описание |
|---|---|---|
| `--port` | `9900` (`DEFAULT_PORT`) | Порт dispatcher-а |
| `--bind` | `0.0.0.0` (`DEFAULT_BIND`) | Bind-адрес (0.0.0.0 = виден с Anbernic по WiFi) |

Dispatcher:
- spawn-ит `pi_relay.py --persistent` (по одному harness на проект) при `harness_request{cwd}`
- хранит per-cwd `{port,pid,proc}`, prune-ит dead, на SIGTERM убивает все
- команды: `harness_request`, `harness_stop`, `harness_status`, `harness_list`, `ping`

### Алиас

```bash
alias pi-relay-up='PYTHONUNBUFFERED=1 python3 /Users/olegkolokolov/Projects/PIAssistent/_stage/relay/pi_dispatcher.py --port 9900'
```

> 💡 **Изменено вручную** — раньше `pi-relay-up` запускал `pi_relay.py` (один relay-инстанс).
> Теперь запускает **dispatcher**, который управляет несколькими per-project harness-ами.
> Старый `pi_relay.py` всё ещё доступен как отдельный скрипт (см. §3 «Примечания»).

---

## 2. Запуск приложения на Mac (локальный тест)

```bash
cd /Users/olegkolokolov/Projects/PIAssistent

# Шаг 1: собрать (release)
cargo build --release --manifest-path stt-comparator/Cargo.toml
# → stt-comparator/target/release/pi-link  (~4.4 MB, Mach-O)

# Шаг 2: запустить dispatcher relay (Terminal 1)
pi-relay-up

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

# 4. Залить бинарь + порт-файлы (gptk — маппинг геймпада)
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@192.168.1.209:/roms/ports/pilink/pi-link.aarch64
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/port/PI-Link.sh root@192.168.1.209:/roms/ports/PI-Link.sh
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/port/pilink.gptk root@192.168.1.209:/roms/ports/pilink/

# 5. Распространить PI-Link.sh во ВСЕ 6 локаций + обновить IP (ES запускает корневой!)
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "
OLD=\$(grep 'export PI_RPC_HOST' /roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
for f in /roms/ports/PI-Link.sh /roms/ports/pilink/PI-Link.sh \
         /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh \
         /storage/games-internal/roms/ports/PI-Link.sh \
         /storage/games-internal/roms/ports/pilink/PI-Link.sh; do
  cp /roms/ports/PI-Link.sh \$f 2>/dev/null
  sed -i \"s/\$OLD/$MAC_IP/\" \$f 2>/dev/null
  chmod +x \$f 2>/dev/null
done
grep 'export PI_RPC_HOST' /roms/ports/PI-Link.sh
"
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh** (делается в шаге 5).
⚠️ **Писать во все 6 локаций** — иначе ES может запустить рассинхронную старую копию
(ES запускает `/roms/ports/PI-Link.sh` — корневой, не подпапку).

### Алиас `pi-deploy` (всё одной командой)

```bash
alias pi-deploy='MAC_IP=$(ipconfig getifaddr en0) && echo "Mac IP: $MAC_IP" && cd /Users/olegkolokolov/Projects/PIAssistent && cargo zigbuild --release --target aarch64-unknown-linux-gnu --manifest-path stt-comparator/Cargo.toml && kill -9 $(lsof -t -i :9900) 2>/dev/null; ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "killall pi-link.aarch64 2>/dev/null; cp /roms/ports/pilink/pi-link.aarch64 /roms/ports/pilink/pi-link.aarch64.bak 2>/dev/null" && scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link root@192.168.1.209:/roms/ports/pilink/pi-link.aarch64 && scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic stt-comparator/port/PI-Link.sh root@192.168.1.209:/roms/ports/PI-Link.sh && scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic stt-comparator/port/pilink.gptk root@192.168.1.209:/roms/ports/pilink/ && ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "OLD=\$(grep \"export PI_RPC_HOST\" /roms/ports/PI-Link.sh | sed '\''s/.*=\"//;s/\"$//'\''); for f in /roms/ports/PI-Link.sh /roms/ports/pilink/PI-Link.sh /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh /storage/games-internal/roms/ports/PI-Link.sh /storage/games-internal/roms/ports/pilink/PI-Link.sh; do cp /roms/ports/PI-Link.sh \$f 2>/dev/null; sed -i \"s/\$OLD/$MAC_IP/\" \$f 2>/dev/null; chmod +x \$f 2>/dev/null; done; grep \"export PI_RPC_HOST\" /roms/ports/PI-Link.sh" && PYTHONUNBUFFERED=1 python3 /Users/olegkolokolov/Projects/PIAssistent/_stage/relay/pi_dispatcher.py --port 9900 > /tmp/dispatcher.log 2>&1 & echo "✓ Deployed (Mac IP: $MAC_IP) + dispatcher restarted (PID $!)"'
```

Что делает `pi-deploy`:
1. `MAC_IP=$(ipconfig getifaddr en0)` — узнать Mac IP
2. `cargo zigbuild --release --target aarch64-unknown-linux-gnu` — cross-compile
3. `kill -9 $(lsof -t -i :9900)` — убить процесс на порту 9900
4. SSH: `killall pi-link.aarch64` + бэкап бинаря на Anbernic
5. `scp` бинаря + `PI-Link.sh` + `pilink.gptk` на Anbernic
6. SSH: распространить `PI-Link.sh` во все 6 локаций с обновлением IP + `chmod +x`
7. Запустить **`pi_dispatcher.py`** (`/tmp/dispatcher.log`) — dispatcher control plane, не старый relay

> ✅ `pi-deploy` в конце запускает **`pi_dispatcher.py`** (dispatcher), а не старый `pi_relay.py`. Warnings о рассинхроне сняты 2026-07-30.

### Альтернатива: деплой по USB (если WiFi недоступен)

```bash
# Подключить Anbernic по USB CDC-NCM, затем:
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@fe80::2%en13:/roms/ports/pilink/pi-link.aarch64
# Или по IPv4: root@192.168.44.2
```

Сборка: ~2.5 мин с нуля, ~10 сек инкрементальная.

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

## 6. Типовой порядок запуска системы

1. **Mac:** `pi-relay-up` → dispatcher слушает `0.0.0.0:9900`, логи в терминале
2. **Mac (тест):** `./stt-comparator/target/release/pi-link` → app коннектится к dispatcher на `127.0.0.1:9900`
3. **Anbernic:** запустить PI Link через EmulationStation → app коннектится к dispatcher на `192.168.1.2:9900`
4. Dispatcher spawn-ит persistent harness (`pi_relay.py --persistent`) для выбранного проекта по `harness_request{cwd}`
5. Harness держит живой PI agent (`pi --mode rpc -c`) — переключение проекта = reattach к тёплому harness

## 7. Диагностика запуска

- **«✗ PI dispatcher not running»** в app → dispatcher не запущен на Mac: `pi-relay-up`
- **«Address already in use»** → `pi-relay-kill`, затем `pi-relay-up`
- **Anbernic: «PI relay unreachable»** → Mac IP изменился (DHCP) или запущена старая копия PI-Link.sh → `pi-deploy` (или ручное обновление IP, см. [[device_cheatsheet#anbernic-pi-relay-unreachable]])
- Проверить relay на Mac: `lsof -i :9900 -P -n`
- Проверить dispatcher: на Mac отправить `{"cmd":"ping"}` на порт 9900, либо смотреть логи терминала где запущен `pi-relay-up`

## 8. Примечания

- `pi_relay.py` — исходный PTY relay (один PI на клиента, или persistent). Всё ещё используется dispatcher-ом как per-project harness. Полная команда: `python3 _stage/relay/pi_relay.py --port 9900 [--persistent] [--cwd <dir>] [--bind 0.0.0.0] [--pi-cmd "pi --mode rpc -c"] [--debug]`. Прямой запуск без dispatcher = legacy-режим (один проект, без переключения).
- `pi_relay_persistent.py` — отдельный persistent-relay для экспериментов (см. [[pi_link_architecture#режимы-relay]]).
- Dispatcher spawn-ит harness с `pi_relay.py --persistent` автоматически — вручную `pi_relay.py` запускать обычно не нужно.

## Связанные wiki-страницы

- [[pi_link_architecture]] — архитектура, dispatcher, harness registry
- [[device_cheatsheet]] — устройство, SSH, деплой-детали, переменные окружения
- [[pi_rpc_protocol]] — протокол PI → dispatcher → relay
- [[rpc_client_implementation]] — `PiRpcClient.connect_by_cwd`
