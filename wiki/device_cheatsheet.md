---
title: Device Cheatsheet
tags: [device, quick]
related: [[pi_link_architecture]], [[pi_rpc_protocol]]
source: ../anbernic_setup.md (raw)
---

# Anbernic RG35XX Pro — Cheatsheet

> Быстрый доступ к ключевым фактам о устройстве. Полный подробный источник: [[../anbernic_setup.md]].
>
> **Агент:** читай этот файл, не anbernic_setup.md, если вопрос про устройство. Читай raw source только для deep-dive по SD/ROM или редким случаям.

## Подключение

| Что | Значение |
|---|---|
| Устройство | Anbernic RG35XX Pro, Allwinner H700, aarch64 |
| Прошивка | ROCKNIX 20260628 nightly, branch `next` |
| USB-режим | **CDC-NCM** (НЕ RNDIS, НЕ ECM) |
| Mac интерфейс | `en13` |
| IPv6 link-local | `fe80::2%en13` |
| IPv4 статика | `192.168.44.2/24` (DHCP раздаёт Mac-у) |
| WiFi IP | `192.168.1.209` |
| SSH команда | `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209` |
| Ключ | `~/.ssh/id_ed25519_anbernic` (без passphrase) |
| Пароль | `rocknix` |
| Директория порта | `/storage/roms/ports/pilink/` |
| Запуск | `PI-Link.sh` (или через EmulationStation: Ports → PI Link → A) |

## Сборка для Anbernic (cross-compile)

Требует: `cargo-zigbuild` и Rust target `aarch64-unknown-linux-gnu`.

```bash
# Установка zigbuild (один раз)
brew install zig
cargo install cargo-zigbuild
rustup target add aarch64-unknown-linux-gnu

# Сборка
cd stt-comparator
cargo zigbuild --release --target aarch64-unknown-linux-gnu
# → target/aarch64-unknown-linux-gnu/release/pi-link (~8.2 MB, ELF aarch64, stripped)
```

Время сборки: ~2.5 мин (с нуля), ~10 сек (инкрементальная).

## Деплой на устройство

### По WiFi (предпочтительно)

> **Используйте алиас `pi-deploy`** — он делает всё сразу (build + scp во все 6 локаций + IP update + relay restart).

Ручной деплой:
```bash
MAC_IP=$(ipconfig getifaddr en0)
REMOTE=root@192.168.1.209
SSH_OPTS="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic"

# Бэкап текущего бинаря
ssh $SSH_OPTS $REMOTE "cp /roms/ports/pilink/pi-link.aarch64 /roms/ports/pilink/pi-link.aarch64.bak"

# Залить бинарь + порт-файлы
scp $SSH_OPTS stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    $REMOTE:/roms/ports/pilink/pi-link.aarch64
scp $SSH_OPTS stt-comparator/port/PI-Link.sh $REMOTE:/roms/ports/PI-Link.sh
scp $SSH_OPTS stt-comparator/port/pilink.gptk $REMOTE:/roms/ports/pilink/

# Обновить IP + cover.png + перезапуск ES
ssh $SSH_OPTS $REMOTE "
OLD=\$(grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
sed -i \"s/\$OLD/$MAC_IP/\" /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
chmod +x /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
systemctl restart essway  # сервис называется essway (EmulationStation-with-Sway)
"
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh после scp!**

### По USB (если WiFi недоступен)

Подключить Anbernic по USB, подключить CDC-NCM:

```bash
SSH_OPTS="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic"
scp $SSH_OPTS stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@fe80::2%en13:/roms/ports/pilink/pi-link.aarch64
# Или по IPv4: root@192.168.44.2
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh после scp!**

### Структура файлов на устройстве

⚠️ **Все 6 "копий" PI-Link.sh — это hardlinks на 2 реальных файла. Обновлять нужно только 2!**

Проверено (inode analysis, 2026-08-07):
- `/roms` → **симлинк** на `/storage/roms` (`lrwxrwxrwx /roms -> /storage/roms`)
- Все 3 корневых `PI-Link.sh` — hardlinks (inode 851985):
  - `/roms/ports/PI-Link.sh` (через symlink → /storage/roms)
  - `/storage/roms/ports/PI-Link.sh` ← **реальный файл #1**
  - `/storage/games-internal/roms/ports/PI-Link.sh` (hardlink)
- Все 3 `pilink/PI-Link.sh` — hardlinks (inode 75453):
  - `/roms/ports/pilink/PI-Link.sh` (через symlink → /storage/roms)
  - `/storage/roms/ports/pilink/PI-Link.sh` ← **реальный файл #2**
  - `/storage/games-internal/roms/ports/pilink/PI-Link.sh` (hardlink)

`cp` перезаписывает через существующий inode (truncate+write), поэтому все hardlinks остаются синхронизированы. **Достаточно обновить только 2 уникальных файла** — остальные обновятся автоматически.

ES recovery XML (`/storage/.config/emulationstation/recovery/ports/PI-Link.xml`):
```xml
<path>./PI-Link.sh</path>  ← резолвится в /roms/ports/PI-Link.sh → /storage/roms/ports/PI-Link.sh
```

**Реально обновлять нужно только 2 файла** (остальные — hardlinks):
```
/storage/roms/ports/PI-Link.sh          ← ЗАПУСКАЕТСЯ ES! (inode 851985)
/storage/roms/ports/pilink/PI-Link.sh   ← подпапка (inode 75453)
```

Бинарь и ресурсы (только в подпапке pilink/):
```
/roms/ports/pilink/
├── pi-link.aarch64      ← основной бинарь
├── pi-link.aarch64.bak  ← бэкап прошлой версии
├── pilink.gptk          ← маппинг геймпада → клавиши
├── port.json            ← метаданные PortMaster
├── cover.png            ← обложка для EmulationStation (ES показывает именно её!)
├── screenshot.png       ← скриншот (должен = cover.png, ES игнорирует screenshot)
├── gameinfo.xml         ← описание (image: ./pilink/cover.png)
├── README.md            ← описание порта
└── log.txt              ← последний лог запуска
```

⚠️ **ES показывает `cover.png`, а не `screenshot.png`!** После обновления `screenshot.png` нужно:
```bash
cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
systemctl restart essway  # сервис называется essway (EmulationStation-with-Sway)
```

## Сборка для macOS (тестовый запуск)

```bash
cd stt-comparator
cargo build --release
# → target/release/pi-link (~4.4 MB, Mach-O x86_64/arm64)
```

Время сборки: ~70 сек (с нуля), ~5 сек (инкрементальная).

```bash
# Terminal 1: Dispatcher relay (control plane)
pi-relay-up

# Terminal 2: PI Link (на Mac default PI_RPC_HOST=127.0.0.1 — уже правильный!)
./stt-comparator/target/release/pi-link
# Или с Anbernic-легендой:
PI_LINK_PLATFORM=anbernic ./stt-comparator/target/release/pi-link
```

> 💡 `PI_RPC_HOST` определяется автоматически по платформе (см. секцию выше).
> Ручное определение требуется только при нестандартной топологии сети.

### Алиасы в `~/.zshrc`

> ⚠️ **Архитектура сменилась на dispatcher.** Алиас `pi-relay-up` теперь запускает **`pi_dispatcher.py`** (control plane, управляющий per-project harness-ами), а не старый `pi_relay.py`. Полные команды и пояснения: [[system_startup]].

| Алиас | Действие |
|---|---|
| `pi-relay-up` | Запустить **dispatcher relay** (`pi_dispatcher.py --port 9900`) на Mac |
| `pi-relay-kill` | Убить process на порту 9900 и освободить порт |
| `pi-deploy` | **Функция с авто-детектом:** USB (CDC-NCM, `192.168.44.2`) приоритетнее WiFi (`192.168.1.209`). Cross-compile → scp → обновить IP в 2 реальных файлах → dispatcher. |

> Полные команды и пояснения: [[system_startup]].

### Если "Address already in use"

Порт 9900 занят старым процессом relay. Убить его:
```bash
pi-relay-kill
# или вручную:
kill -9 $(lsof -t -i :9900) 2>/dev/null
```

### Anbernic: "PI relay unreachable"

**Причина (в порядке вероятности):**
1. IP Mac изменился (DHCP) — PI-Link.sh содержит старый IP
2. Запущена **старая копия** PI-Link.sh — ES запускает `/roms/ports/PI-Link.sh` (корень!), не подпапку
3. Relay завис (CLOSE_WAIT в lsof) — нужен `pi-relay-kill` и перезапуск

**Решение:** `pi-deploy` (решает все 3 причины)

**Ручное обновление IP** (если Mac DHCP дал новый IP):
```bash
MAC_IP=$(ipconfig getifaddr en0)
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "
OLD=\$(grep 'export PI_RPC_HOST' /roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
for f in /roms/ports/PI-Link.sh /roms/ports/pilink/PI-Link.sh \\
         /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh \\
         /storage/games-internal/roms/ports/PI-Link.sh \\
         /storage/games-internal/roms/ports/pilink/PI-Link.sh; do
  sed -i \"s/\$OLD/$MAC_IP/\" \$f 2>/dev/null
done
"
```

**Диагностика:**
```bash
# На Mac: проверить relay
lsof -i :9900 -P -n
# Если ESTABLISHED или CLOSE_WAIT — kill + перезапуск

# На Anbernic: проверить что env видит процесс
cat /proc/$(pidof pi-link.aarch64)/environ | tr '\0' '\n' | grep PI_RPC

# Последняя строка лога
ssh ... cat /storage/roms/ports/pilink/log.txt
```

**Совет:** Зарезервируй статический IP для Mac в настройках роутера (DHCP reservation).

Ожидаемый log:
```
[pi-rpc] Connecting to 127.0.0.1:9900…
[pi-rpc] Connected to PI relay at 127.0.0.1:9900
[pi-rpc] Current model: openrouter/qwen/qwen3.7-plus
[pi-rpc] 276 models available
```

### Эмуляция устройства — `PI_LINK_PLATFORM`

Платформа определяет легенду hint bar и привязку клавиш page navigation.
Build-time: `linux + aarch64` → Anbernic, иначе Mac. Env var имеет приоритет.

| Платформа | Select | Back | pageUp | pageDown |
|---|---|---|---|---|
| **Mac** (по умолчанию) | `Enter` | `Esc` | `Q` | `Z` |
| **Anbernic** | `A` | `B` | `L1` | `R1` |

## Управление (gptokeyb → клавиши)

Маппинг геймпада Anbernic → клавиши через gptokeyb (`pilink.gptk`),
 приложение слушает key events от winit. См. `anbernic_setup.md` §9.4.

| Кнопка | Клавиша | Действие | Mac-аналог |
|---|---|---|---|
| A | Enter / Space | Select / Record / Confirm | `Enter` |
| B | Escape | Back / Quit app (на Dashboard) | `Esc` |
| X | X | Send (NewSession) | `X` |
| Y | Backspace | Clear (с диалогом) | `Y` / `Backspace` |
| ⇅ / L-stick | ↑↓ | Navigate / Scroll | `↑↓` |
| L1 | PageUp | pageUp (все списки) | `Q` |
| R1 | PageDown | pageDown (все списки) | `Z` |

Примечания:
- pageUp/pageDown **clamp** на границах (стоп на первом/последнем), wrap-around только у построчного `↑↓`.
- Легенда hint bar автоматически выбирает клавиши по платформе (`PI_LINK_PLATFORM`, см. ниже).

## Дисплей-сервер

**Sway (Wayland)**, НЕ X11. Переменные:
- `SWAYSOCK=/var/run/0-runtime-dir/sway-ipc.0.sock`
- `XDG_RUNTIME_DIR=/var/run/0-runtime-dir`

## Переменные окружения PI Link

| Var | Mac default | Anbernic default | Описание |
|---|---|---|---|
| `PI_RPC_HOST` | `127.0.0.1` | `192.168.1.2` | Хост relay (определяется платформой автоматически) |
| `PI_RPC_PORT` | `9900` | `9900` | Порт TCP relay |

Default `PI_RPC_HOST` определяется `platform::current()` (см. [[pi_link_architecture]]):
- На **Mac** — `127.0.0.1` (relay работает локально).
- На **Anbernic** — `192.168.1.2` (Mac IP в локальной сети).
- Env var всегда имеет приоритет.

## Критические грабли (проверено)

- ❌ **НЕ делать `systemctl restart essway`** — ломает Sway DRM
- ⚠️ Warmup guard 3 сек — защита от gptokeyb в начале сессии
- ⚠️ `--key=value` одним аргументом для sherpa-onnx (НЕ пробел)
- ⚠️ `grim` (скриншот) требует `XDG_RUNTIME_DIR=/var/run/0-runtime-dir`
- ⚠️ PI agent **требует PTY** — `subprocess.PIPE` не работает, только PTY relay (см. [[pi_rpc_protocol#transport]])



## STT (sherpa-onnx)

- Путь: `/storage/sherpa-onnx/`
- Модель: int8 (единственная оставленная)
- Время загрузки: ~45 с
- VoiceInput fallback: на Mac (где нет STT) используется текстовое поле `TextEdit`

## Связанные wiki-страницы

- [[pi_link_architecture]] — архитектура приложения
- [[pi_rpc_protocol]] — протокол PI → Mac
- [[rpc_client_implementation]] — как это реализовано
- [[../anbernic_setup.md]] — полный raw source
