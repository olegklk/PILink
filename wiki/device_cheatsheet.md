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
| WiFi IP | **динамический (DHCP)** — сменился с 192.168.1.209; надёжно: `dns-sd -G v4 H700.local` (mDNS инстанс `H700`, `_ssh._tcp`), текущий был `192.168.31.94` |
| SSH команда | `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@H700.local` (или по актуальному IP) |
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

Детали деплоя (WiFi/USB, hardlinks, структура файлов, cover.png) вынесены в отдельную страницу → [[anbernic_deploy]].

Кратко: используйте алиас `pi-deploy` (build + scp + IP update + restart). Обновлять нужно только 2 реальных файла (остальные — hardlinks).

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

> ⚠️ **Архитектура сменилась на dispatcher.** Алиас `pi-relay-up` запускает **TypeScript relay** (`bun run src/index.ts --port 9900`) — control plane, управляющий per-project harness-ами (замена `pi_relay.py` + `pi_dispatcher.py`). Полные команды и пояснения: [[system_startup]].

| Алиас | Действие |
|---|---|
| `pi-relay-up` | Запустить **TypeScript relay** (`bun run src/index.ts --port 9900`) на Mac |
| `pi-relay-kill` | Убить process на порту 9900 и освободить порт |
| `pi-deploy` | **Функция с авто-детектом:** USB (CDC-NCM, `192.168.44.2`) приоритетнее WiFi (`192.168.1.209`). Cross-compile → scp → обновить IP в 2 реальных файлах → dispatcher. |

> Полные команды и пояснения: [[system_startup]].


### Типовые проблемы и диагностика

Решение проблем «Address already in use», «PI relay unreachable», ручное обновление IP, диагностика relay → [[anbernic_troubleshooting]].


### Эмуляция устройства — `PI_LINK_PLATFORM`

Платформа определяет легенду hint bar и привязку клавиш page navigation.
Build-time: `linux + aarch64` → Anbernic, иначе Mac. Env var имеет приоритет.

| Платформа | Select | Back | pageUp | pageDown |
|---|---|---|---|---|
| **Mac** (по умолчанию) | `Enter` | `Esc` | `Q` | `Z` |
| **Anbernic** | `A` | `B` | `L2` | `R1` |

## Управление (gptokeyb → клавиши)

Маппинг геймпада Anbernic → клавиши через gptokeyb (`pilink.gptk`),
 приложение слушает key events от winit. См. `anbernic_setup.md` §9.4.

| Кнопка | Клавиша | Действие | Mac-аналог |
|---|---|---|---|
| A | Enter / Space | Select / Record / Confirm | `Enter` |
| B | Escape | Back / Quit app (на Dashboard) | `Esc` |
| X | X | Send (NewSession) | `X` |
| Y | Backspace | Tab-цикл зон (SessionView, Dashboard) / Del / Menu | `Y` / `Backspace` |
| ⇅ / L-stick | ↑↓ | Navigate / Scroll (по строке) | `↑↓` |
| L1 | PageDown | pageDown (все списки) | `Z` |
| L2 | PageUp | pageUp (все списки) | `Q` |
| R1 | PageDown | pageDown (все списки; OSK-режим toggle) | `Z` |
| R2 | PageUp | pageUp (все списки) | `Q` |
| ← (SessionView) | ← | **pageUp** (листание сессии) | — |
| → (SessionView) | → | **pageDown** (листание сессии) | — |

Примечания:
- Плечи: верхнее (L1/R1) = pgDn, триггер (L2/R2) = pgUp — обе стороны (лево-/праворукие).
- ← → в SessionView (только Anbernic) — листание страницы; hint bar показывает стрелки.
- Переключение зон заголовка (SessionView) и фокуса (Dashboard) — **Y** (раньше ←→).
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

> 💡 **С 2026-09-02** `PI_RPC_HOST` — только **fallback**. Приложение само находит
> демон через mDNS (`_pilink._tcp`) и reverse-UDP (порт 4900), поэтому запечённый
> IP не обязателен. Нужен лишь если ни один механизм не сработал. Детали:
> [[typescript_relay#автообнаружение-демона]] и [[../wiki/log]].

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

- [[anbernic_deploy]] — деплой на устройство (WiFi/USB, hardlinks, структура файлов)
- [[anbernic_troubleshooting]] — диагностика «Address already in use», «PI relay unreachable»
- [[pi_link_architecture]] — архитектура приложения
- [[pi_rpc_protocol]] — протокол PI → Mac
- [[rpc_client_implementation]] — как это реализовано
- [[../anbernic_setup.md]] — полный raw source
