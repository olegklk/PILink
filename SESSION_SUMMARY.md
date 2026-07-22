# Сессия: STT Comparator на Anbernic RG35XX Pro — итог

Дата: 2026-07-17
Проект: `~/Projects/PIAssistent/`

---

## Что было сделано (кратко)

1. **Установили и проверили on-device распознавание русской речи** на Anbernic RG35XX Pro (ROCKNIX, Allwinner H700, aarch64) через `sherpa-onnx`.
2. **Написали PortMaster-порт «STT Comparator»** — приложение на Rust+egui для визуального сравнения двух streaming-моделей STT в real-time (текст появляется по мере речи).
3. Прошли через несколько итераций архитектуры: offline → offline-ws-server (keep-alive) → online-ws-server (streaming). Финал: **одна модель в памяти, загрузка при смене фокуса**.
4. Финальный бинарь залит на устройство, но **не проверен end-to-end после ребута устройства** (требуется холодный рестарт — после `systemctl restart essway` Sway/DRM pipeline сломался, экран чёрный).

---

## 1. sherpa-onnx на Anbernic — установка

### Доступ к устройству
- **USB-gadget (CDC-NCM)**: `192.168.44.2`, ключ `~/.ssh/id_ed25519_anbernic`, `HOME=/storage`.
- **WiFi** (wlan0): `192.168.1.209` — **используется когда USB-порт занят микрофоном** (gadget отпускается).
- Канонический документ: `anbernic_setup.md` (обновлён разделами §8, §9).

### Установлено в `/storage/sherpa-onnx/`
| Компонент | Путь |
|---|---|
| static-сборка aarch64 (v1.10.45) | `sherpa-onnx-v1.10.45-linux-aarch64-static/bin/` |
| silero VAD | `silero_vad.onnx` (пока не используется в streaming-приложении) |
| **offline int8** (рус) | `sherpa-onnx-zipformer-ru-int8-2025-04-20/` (67 MB) |
| **offline small** (рус) | `sherpa-onnx-small-zipformer-ru-2024-09-18/` (24 MB) |
| **streaming int8** (рус) | `sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16/` (25 MB encoder) |
| **streaming full fp32** (рус) | `sherpa-onnx-streaming-zipformer-small-ru-vosk-2025-08-16/` (87 MB encoder) |

**Ключевое:** offline-модели НЕ работают с online-ws-server (нужны streaming-модели; offline-модель даёт `encoder_dims does not exist in the metadata`).

### Подтверждённые тесты
- `sherpa-onnx-offline` на test_wavs/0.wav → `"я тебя люблю"` ✓ (RTF 0.259 int8, 0.192 small)
- Запись с USB-микрофона (`arecord plughw:1,0 -d 6`) + offline-распознавание → `"раз-два три-четыре пять"` ✓
- `sherpa-onnx-online-websocket-server` (streaming) + Python WS-клиент → частичные результаты `я` → `тебя` → `тебя люблю` с `is_final:false/true` ✓

### Грабли sherpa-onnx (задокументированы в anbernic_setup.md §8)
1. `--key=value` одним аргументом (не `--key value`) — иначе `Invalid option`.
2. `HOME=/storage`, не `/root` — `~/.asoundrc` должен быть `/storage/.asoundrc`.
3. PipeWire перехватывает default ALSA → бинарники `*-microphone-*` на PortAudio не видят USB-микрофон (`Num devices: 0`).
4. `sherpa-onnx-alsa-offline` ждёт Enter (Push-To-Enter), не free-running.
5. `vad-microphone-offline-asr` не принимает `device_name`.
6. Загрузка модели ~40-50 с (onnxruntime + encoder с SD) — **одноразовый startup**, держать процесс живым.

### USB-микрофон
- LCS USB Audio → card 1, capture device `plughw:1,0`.
- Встроенный H616-кодек (card 0) имеет только playback.
- При подключении микрофона USB-gadget отпускается → `192.168.44.2`/`en13` исчезают. Использовать WiFi `192.168.1.209`.

---

## 2. STT Comparator — приложение (Rust + egui)

### Стек
- **Язык:** Rust 1.96, `eframe`/`egui` 0.29 (immediate-mode UI, glow/OpenGL backend).
- **Кросс-компиляция с Mac:** `rustup target add aarch64-unknown-linux-gnu` + `brew install zig` + `cargo install cargo-zigbuild`. Zig даёт libc, Docker не нужен.
- **Сборка:** `cd ~/Projects/PIAssistent/stt-comparator && cargo zigbuild --release --target aarch64-unknown-linux-gnu` → `target/aarch64-unknown-linux-gnu/release/stt-comparator` (7.9 MB ELF aarch64, glibc 2.0.0).
- **Деплой:** `scp` бинарь + `sttcomparator.gptk` в `/storage/roms/ports/sttcomparator/`, launch-скрипт `STT Comparator.sh` в корень `/storage/roms/ports/`.

### Исходники (Mac)
```
~/Projects/PIAssistent/stt-comparator/
  Cargo.toml
  src/main.rs                ← финальная версия (single-model streaming)
  port/
    STT Comparator.sh         ← launch-скрипт (gptokeyb + swaymsg focus)
    sttcomparator.gptk        ← маппинг геймпада → клавиши
    port.json, gameinfo.xml, README.md, cover.png, screenshot.png
```

### Структура порта на устройстве
```
/storage/roms/ports/
  STT Comparator.sh            ← launch (ES сканирует .sh в корне ports)
  gamelist.xml                 ← metadata + cover для ES
  sttcomparator/
    stt-comparator.aarch64     ← бинарь (7.9 MB)
    sttcomparator.gptk         ← A=enter, B=esc, Y=backspace, L2=pageup, R2=pagedown
    port.json, gameinfo.xml, README.md, cover.png, screenshot.png
```

### Архитектура (финальная, single-model)
- **Одна модель в памяти** (чтобы не было RAM-конкуренции между моделями — влияет на результат).
- При смене фокуса (D-Pad/Tab) текущий `sherpa-onnx-online-websocket-server` убивается, грузится модель новой панели (~40с).
- Статус-пилл панели: **COLD** (серый) → **LOADING…** (жёлтый) → **READY** (зелёный) → **● LISTENING** (красный) → **DONE** (зелёный) → **ERROR** (красный).
- Streaming: `arecord` (raw PCM int16, stdout) → sender-thread читает чанками по 8000 семплов (0.5с), конвертирует int16→float32, шлёт WS-binary на сервер → recv-thread читает WS-text JSON `{"text":..., "segment":N, "is_final":bool}` и обновляет state.
- **Цвет текста:** committed (final_segments) — белый; partial во время listening — жёлтый; после DONE весь текст белый.
- Layout: 2 панели друг под другом, 640×480, высота вычисляется с учётом margin рамки; текст 28px, top-left, ScrollArea со stick_to_bottom во время listening, ручной скролл L2/R2 (PageUp/Down).
- Выход: B/Start/Esc/Q → `std::process::exit(0)` (ViewportCommand::Close ненадёжен на Wayland).

### Управление (gptokeyb → клавиши)
| Кнопка | Клавиша | Действие |
|---|---|---|
| A | Enter | start/stop streaming на активной панели |
| B | Esc | выход |
| X | X | очистить обе |
| Y | Backspace | очистить активную |
| D-Pad ⇅ / L1/R1 | Up/Down/Tab | сменить фокус (грузит новую модель) |
| L2 | PageUp | скролл текста вверх |
| R2 | PageDown | скролл текста вниз |
| Start | Esc | выход |

### WebSocket-протокол sherpa-onnx (минимальный клиент на чистом Rust, без доп. крейтов)
1. TCP connect → WS-handshake (`Sec-WebSocket-Key` base64).
2. Text-фрейм `{"sample_rate":16000}` — init.
3. Binary-фреймы с float32 LE samples (чанк = 8000 семплов).
4. Ответ — text-фреймы JSON с `text`, `segment`, `is_final`.
5. Закрытие сокета = конец потока (сервер flushes final segment).

### Запуск для теста по SSH (без ES)
```bash
ssh -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 \
  "cd /storage/roms/ports/sttcomparator && \
   rm -f /tmp/stt_ws_server.log /tmp/app.log && \
   WAYLAND_DISPLAY=wayland-1 DISPLAY=:0.0 XDG_RUNTIME_DIR=/var/run/0-runtime-dir \
   SWAYSOCK=/var/run/0-runtime-dir/sway-ipc.0.sock \
   nohup setsid ./stt-comparator.aarch64 >/tmp/app.log 2>&1 </dev/null & echo PID=\$!"
# ~50с ждать загрузки модели, затем:
# ssh ... "export SWAYSOCK=...; swaymsg '[title=\"STT Comparator\"] focus,fullscreen enable'"
# скриншот: grim /tmp/x.png (нужны WAYLAND_DISPLAY, XDG_RUNTIME_DIR в env)
```

---

## 3. Текущее состояние и что осталось

### Финальный бинарь залит, НО не проверен end-to-end
- Последняя версия (single-model streaming, все 5 фиксов) собрана и залита на устройство (PID был 9844, потом перезапускали).
- **Причина невроверки:** после `systemctl restart essway` (который я делал чтобы сбросить чёрный GL-контекст) DRM/GBM-pipeline Sway сломался — ES и приложение рендерят чёрный экран (972 байт PNG, 1 цвет). **Лечится только полным ребутом устройства.**

### 5 фиксов в финальной версии (по замечаниям пользователя)
1. ✅ **Правый край панелей** — убран `set_width`, панель не переполняется вправо.
2. ✅ **Нижняя панель видна** — `panel_h = (avail.y - gap)/2 - 12` с учётом inner-margin рамки; `text_h = panel_h - 40`.
3. ✅ **Старт/стоп надёжно** — `arecord_child` убивается при stop, что разблокирует `read()` в sender-thread (раньше `join()` зависал → приложение зависало).
4. ✅ **Повторный старт** — stop дожидается потоков через `join()`, состояние сбрасывается.
5. ✅ **Одна модель в памяти** — `loaded_model`/`loading_model`/`switch_requested`; при смене фокуса убивает сервер и грузит новую модель (~40с, LOADING). Вторая панель = COLD.

---

## 4. Что делать в новой сессии

### Шаг 1: Перезагрузить Anbernic
Пользователь должен сделать полный ребут устройства (не `systemctl restart essway`). После:
- WiFi поднимется сам (~30 сек, IP `192.168.1.209`).
- ES и Sway стартуют чисто с рабочим DRM.

### Шаг 2: Проверить доступ
```bash
ssh -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 'uname -m; pgrep -af sway | head -1'
```

### Шаг 3: Запустить приложение удалённо и проверить скриншотом
```bash
ssh -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 \
  "cd /storage/roms/ports/sttcomparator && rm -f /tmp/stt_ws_server.log /tmp/app.log && \
   WAYLAND_DISPLAY=wayland-1 DISPLAY=:0.0 XDG_RUNTIME_DIR=/var/run/0-runtime-dir \
   SWAYSOCK=/var/run/0-runtime-dir/sway-ipc.0.sock \
   nohup setsid ./stt-comparator.aarch64 >/tmp/app.log 2>&1 </dev/null & echo PID=\$!"
# подождать ~50с загрузки int8-модели
# сделать скриншот: grim /tmp/x.png → scp на Mac → проанализировать цвета (panel_bg 28,32,44)
```

### Шаг 4: Тест на устройстве
- Из ES: **Ports → STT Comparator → A**.
- A на верхней (INT8, загрузится за ~40с, статус READY) → говорить → текст жёлтым по мере речи → A снова → DONE, текст белый, метрики `X.XXs · RTF X.XX`.
- D-Pad вниз → фокус на FULL → сервер переключается (LOADING ~40с) → A → та же фраза → сравнить.
- L2/R2 — скролл текста. Y — очистить. B/Start — выход.

### Возможные следующие шаги (если всё работает)
- Проверить производительность int8 vs full на одной и той же фразе.
- Подобрать размер чанка (сейчас 8000 семплов = 0.5с) — меньше = меньше задержка.
- Добавить VAD (silero) для авто-detect речи вместо push-to-talk (если хочется «говорить без кнопки»).
- Перенести в thin-client к PI: распознанный текст → WebSocket-релей → `pi --mode rpc` (prompt command). Архитектура описана в начале сессии (web/PWA + native ASR-bridge на Anbernic, или Flutter).

---

## 5. Полезные команды (шпаргалка)

### Кросс-сборка
```bash
cd ~/Projects/PIAssistent/stt-comparator
cargo zigbuild --release --target aarch64-unknown-linux-gnu
```

### Деплой
```bash
SSH="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic -o StrictHostKeyChecking=no -o ConnectTimeout=10"
ssh $SSH root@192.168.1.209 'pkill -9 stt-comparator; pkill -f sherpa-onnx; sleep 2'
scp $SSH target/aarch64-unknown-linux-gnu/release/stt-comparator \
    root@192.168.1.209:/storage/roms/ports/sttcomparator/stt-comparator.aarch64
scp $SSH port/sttcomparator.gptk port/"STT Comparator.sh" \
    root@192.168.1.209:/storage/roms/ports/sttcomparator/
ssh $SSH root@192.168.1.209 'chmod +x /storage/roms/ports/sttcomparator/stt-comparator.aarch64'
```

### Ручной тест sherpa-onnx offline
```bash
ssh $SSH root@192.168.1.209 'cd /storage/sherpa-onnx
M=sherpa-onnx-zipformer-ru-int8-2025-04-20
B=sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-offline
arecord -D plughw:1,0 -r 16000 -f S16_LE -c 1 -d 6 /tmp/voice.wav
$B --tokens=$M/tokens.txt --encoder=$M/encoder.int8.onnx --decoder=$M/decoder.onnx --joiner=$M/joiner.int8.onnx --num-threads=4 /tmp/voice.wav'
```

### Проверка онлайн-ws-сервера
```bash
ssh $SSH root@192.168.1.209 'cd /storage/sherpa-onnx; M=sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16
nohup setsid sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-online-websocket-server --port=6001 --num-work-threads=2 --tokens=$M/tokens.txt --encoder=$M/encoder.int8.onnx --decoder=$M/decoder.onnx --joiner=$M/joiner.int8.onnx --max-batch-size=2 --loop-interval-ms=10 >/tmp/on.log 2>&1 </dev/null &
sleep 50; grep ":1771" /proc/net/tcp'  # готов когда порт слушается
```

### Скриншот + анализ
```bash
ssh $SSH root@192.168.1.209 'export SWAYSOCK=/var/run/0-runtime-dir/sway-ipc.0.sock WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/var/run/0-runtime-dir; grim /tmp/s.png'
scp -O $SSH root@192.168.1.209:/tmp/s.png /tmp/s.png
python3 -c "..."  # zlib распаковка PNG, подсчёт цветов, проверка bottom rows
```

---

## 6. Канонические документы (обновлять при изменениях)

- **`anbernic_setup.md`** — живой журнал настройки устройства. Раздел §8 (sherpa-onnx STT) и §9 (STT Comparator PortMaster-порт) уже заполнены. **Правило из AGENTS.md:** каждый раз при настройке устройства обновлять этот файл.
- **`AGENTS.md`** — инструкция по workspace (PIAssistent).
- Этот файл (`SESSION_SUMMARY.md`) — точка входа для продолжения.

---

## 7. Нерешённое / риски

- **Чёрный экран после `systemctl restart essway`** — лечится только полным ребутом устройства. Если повторится в новой сессии — НЕ делать `restart essway`; вместо этого убивать только `stt-comparator` и перезапускать его.
- **Выход по B** — работал через `std::process::exit(0)`. Если опять сломается — Start или L2/R2 (start=esc, l2=q в gptk). В крайнем случае Start+Menu (gptokeyb built-in kill).
- **Тест streaming end-to-end на устройстве ещё не проведён** — только Python-клиентом доказано, что сервер отдаёт partial results. UI интеграция (sender/recv threads → egui state) не проверена под live речью через микрофон.
- **WiFi стабильность** — иногда рвётся при долгих scp (85 MB full-модель). Лечится retry или скачиванием на Mac + scp с `-C` compression.

---

## TL;DR для продолжения

> На Anbernic установлен sherpa-onnx с двумя streaming-моделями (int8 + full). Написан Rust+egui PortMaster-порт «STT Comparator» (single-model, streaming real-time). Финальный бинарь залит, нужно **перезагрузить устройство** (не `restart essway`!), затем запустить приложение и проверить end-to-end: запись с микрофона → текст по мере речи → сравнение int8 vs full. Исходники в `~/Projects/PIAssistent/stt-comparator/`, документация в `anbernic_setup.md` §8–§9.
