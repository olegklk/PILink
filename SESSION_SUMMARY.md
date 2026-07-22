# PI Link — Anbernic RG35XX Pro STT-порт

**Статус:** приложение залито и запущено (2026-07-22), end-to-end тест с геймпада не проведён.

---

## Быстрая сводка

- **Устройство:** Anbernic RG35XX Pro, ROCKNIX, Allwinner H700 (aarch64), WiFi `192.168.1.209`
- **SSH:** `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209`
- **Что установлено:** sherpa-onnx v1.10.45 + streaming Zipformer RU int8 (25 MB) в `/storage/sherpa-onnx/sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16/`
- **Приложение:** Rust+egui (eframe 0.29), кросс-компиляция `cargo zigbuild --release --target aarch64-unknown-linux-gnu`
- **Порт на устройстве:** `PI-Link.sh` → `pilink/pi-link.aarch64` (8.3 MB), swaymsg фокусит окно «PI Link»
- **Исходники:** `~/Projects/PIAssistent/stt-comparator/` (бинарь `pi-link`, launch `port/PI-Link.sh`, gptk `port/pilink.gptk`)
- **Канонический документ:** `anbernic_setup.md` §8 (sherpa-onnx), §9 (PI Link порт) — **обновлять при изменениях**

---

## Что готово

✅ sherpa-onnx установлен, модели загружаются (~40с first load)  
✅ Приложение «PI Link» собрано, залито, запущено удалённо — окно 640×480 видно в Sway  
✅ Управление: A=Start/Stop, Y=Clear, L2/R2=Scroll, B/Start=Exit  
✅ WebSocket-протокол: arecord → float32 PCM → sherpa-online-ws-server → partial/final JSON

---

## Что осталось

❓ **Тест с геймпада на устройстве** — запуск из ES: Ports → PI Link → A → говорить → текст должен появиться  
❓ **Проверить стабильность** — несколько записей подряд, нет ли зависаний sender/recv threads

---

## Возможные дальнейшие шаги

- **VAD (silero)** — continuous listening вместо push-to-talk (модель `/storage/sherpa-onnx/silero_vad.onnx` уже есть)
- **Тонкий клиент к PI** — распознанный текст → WebSocket → `pi --mode rpc` (архитектура в §1.8 anbernic_setup.md)
- **Уменьшить задержку** — чанк сейчас 8000 семплов (0.5с), можно попробовать 4000 (0.25с)

---

## Шпаргалка для новой сессии

```bash
# Проверить доступ
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 'uname -m; pgrep -af sway | head -1'

# Запустить PI Link удалённо
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 <<'EOF'
pkill -9 pi-link sherpa-onnx 2>/dev/null; sleep 1
cd /storage/roms/ports/pilink
export WAYLAND_DISPLAY=wayland-1 DISPLAY=:0.0 XDG_RUNTIME_DIR=/var/run/0-runtime-dir
SWAYSOCK=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock 2>/dev/null | head -1)
( setsid ./pi-link.aarch64 >/tmp/app.log 2>&1 </dev/null & ) &
sleep 45
swaymsg "[title=\"PI Link\"] focus,fullscreen enable"
grim /tmp/s.png
EOF
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209:/tmp/s.png /tmp/pi-link-screen.png

# Собрать и залить (после изменений в коде)
cd ~/Projects/PIAssistent/stt-comparator
cargo zigbuild --release --target aarch64-unknown-linux-gnu
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 'pkill -9 pi-link'
scp target/aarch64-unknown-linux-gnu/release/pi-link root@192.168.1.209:/storage/roms/ports/pilink/pi-link.aarch64
```

---

## Ключевые грабли

- **НЕ делать `systemctl restart essway`** — ломает Sway DRM, лечится только полным ребутом устройства
- **offline-модели НЕ работают с online-ws-server** — нужны streaming-модели (encoder_dims error)
- **`--key=value` одним аргументом** — иначе sherpa-onnx ругается `Invalid option`
- **USB-микрофон (plughw:1,0)** забирает гаджет — WiFi вместо USB-CDC-NCM
- **Выход по B** — через `std::process::exit(0)` (ViewportCommand::Close ненадёжен на Wayland)

---

## Текущая ветка git

`main` (clean working tree, последний коммит: `fa2e156 Rebrand STT port to PI Link`)
