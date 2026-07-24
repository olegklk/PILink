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

## Сборка и бинари

```bash
# Сборка с Mac
cd /Users/olegkolokolov/Projects/PIAssistent/stt-comparator
cargo zigbuild --release --target aarch64-unknown-linux-gnu
# → stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link

# Stage для PortMaster
_storage/pilink/pi-link.aarch64_ # скопировать бинарь сюда
```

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

| Var | Default | Описание |
|---|---|---|
| `PI_RPC_HOST` | `192.168.1.2` | Хост relay (Mac) |
| `PI_RPC_PORT` | `9900` | Порт TCP relay |

## Критические грабли (проверено)

- ❌ **НЕ делать `systemctl restart essway`** — ломает Sway DRM
- ⚠️ Warmup guard 3 сек — защита от gptokeyb в начале сессии
- ⚠️ `--key=value` одним аргументом для sherpa-onnx (НЕ пробел)
- ⚠️ `grim` (скриншот) требует `XDG_RUNTIME_DIR=/var/run/0-runtime-dir`
- ⚠️ PI agent **требует PTY** — `subprocess.PIPE` не работает, только PTY relay (см. [[pi_rpc_protocol#transport]])

## Mac локальный тест

```bash
# 1. Запустить PTY relay (Mac)
cd /Users/olegkolokolov/Projects/PIAssistent
PYTHONUNBUFFERED=1 python3 _stage/relay/pi_relay.py --port 9900

# 2. Запустить PI Link (Mac, отдельный terminal)
cd /Users/olegkolokolov/Projects/PIAssistent
PI_RPC_HOST=127.0.0.1 PI_RPC_PORT=9900 ./stt-comparator/target/release/pi-link
```

Ожидаемый log:
```
[pi-rpc] Connecting to 127.0.0.1:9900…
[pi-rpc] Connected to PI relay at 127.0.0.1:9900
[pi-rpc] Current model: openrouter/qwen/qwen3.7-plus
[pi-rpc] 276 models available
```

### Эмуляция устройства — `PI_LINK_PLATFORM`

Платформа определяет легенду hint bar и привязку клавиш page navigation.
На Mac по умолчанию — десктопные клавиши; env var переключает на Anbernic
(полезно проверить как будет выглядеть легенда на устройстве).

| Платформа | Select | Back | pageUp | pageDown |
|---|---|---|---|---|
| **Mac** (по умолчанию) | `Enter` | `Esc` | `Q` | `Z` |
| **Anbernic** | `A` | `B` | `L1` | `R1` |

```bash
# Mac, видеть Anbernic-легенду (A/B/L1/R1):
PI_LINK_PLATFORM=anbernic ./stt-comparator/target/release/pi-link

# Mac, дефолт (Enter/Esc/Q/Z):
./stt-comparator/target/release/pi-link
```

Build-time авто-определение: `linux + aarch64` → Anbernic, иначе Mac.
Env var имеет приоритет над авто-определением.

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
