# PI Link — Anbernic RG35XX Pro STT-порт

**Статус:** архитектура модернизирована (2026-07-23), мультирежимный интерфейс с дашбордом, cross-compile проходит.

---

## Быстрая сводка

- **Устройство:** Anbernic RG35XX Pro, ROCKNIX, Allwinner H700 (aarch64), WiFi `192.168.1.209`
- **SSH:** `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209`
- **Что установлено:** sherpa-onnx v1.10.45 + streaming Zipformer RU int8 (25 MB) в `/storage/sherpa-onnx/sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16/`
- **Приложение:** Rust+egui (eframe 0.29), кросс-компиляция `cargo zigbuild --release --target aarch64-unknown-linux-gnu`
- **Порт на устройстве:** `PI-Link.sh` → `pilink/pi-link.aarch64` (8.3 MB), swaymsg фокусит окно «PI Link»
- **Исходники:** `~/Projects/PIAssistent/stt-comparator/src/` (модульная структура)
- **Канонический документ:** `anbernic_setup.md` §8 (sherpa-onnx), §9 (PI Link порт)

---

## Архитектура (обновлено 2026-07-23)

### Модули

```
src/
  main.rs          — точка входа, eframe run_native
  app.rs           — App struct, Mode enum, state machine, key dispatch
  theme.rs         — цвета, шрифты, стили (theme constants)
  stt.rs           — STT engine: sherpa-onnx WS server + arecord + streaming
  voice_input.rs   — переиспользуемый компонент голосового ввода (VoiceInput)
  session.rs       — типы: Session, Model, TokenUsage, PiRpcClient (stub)
  dashboard.rs     — Dashboard с фокусируемыми секциями
```

### Режимы работы (Mode enum)

| Режим | Описание | Активация | Выход |
|---|---|---|---|
| **Dashboard** | Главный экран с секциями | По умолчанию | B = exit app |
| **ModelSelector** | Скроллируемый список моделей | A на «model name» в header | B / A (select) |
| **SessionView** | Просмотр сессии (text viewer) | A на секции Last Session | B = dashboard |
| **NewSession** | Голосовой ввод нового запроса | A на «+» (New Session) | B = draft / X = send |

### Dashboard (главный экран)

```
┌─────────────────────────────────────────────┐
│ anthropic/claude-sonnet-4    4k/200k 0.12$ │ ← шапка
├─────────────────────────────────────────────┤
│ ┌─────────────────────────────────────┐     │
│ │ Research of something and...       │     │
│ │ ● Working                          │     │ ← last session (синий фон)
│ └─────────────────────────────────────┘     │
│ ┌─────────────────────────────────────┐     │
│ │                +                    │     │ ← new session (синий)
│ └─────────────────────────────────────┘     │
│ ⇅:Navigate  A:Select  B:Exit               │
└─────────────────────────────────────────────┘
```

- **Фокус-секции:** ModelName → LastSession → NewSession
- **Статусы сессий и цвета фона:** Working=синий, WaitingUserInput=пурпурный, Done=зелёный
- **Анимация:** пульсирующий индикатор для не-завершённых сессий

### Переиспользуемый компонент VoiceInput

- `VoiceInput::new()` / `new_with_text(&str)` — создание
- `vi.toggle()` — старт/стоп записи
- `vi.clear_all()` — полная очистка
- `vi.text_buffer` — накопленный текст из всех записей
- `vi.draw(ui, available_size)` — отрисовка со статусом, текстом, hints
- `vi.update_engine()` — polling (вызывать каждый кадр)
- Используется в режиме NewSession и будет использоваться в AnswerSelector

### PI RPC тонкий клиент (session.rs)

- `PiRpcClient` — stub с симуляцией lifecycle
- `Model` — `{ provider, model }`, список доступен через `available_models()`
- `Session` — id, title, status, messages
- `TokenUsage` — used/limit/cost_usd
- `SessionStatus`: Working / WaitingUserInput / Done
- RPC-связь с реальным PI daemon будет добавлена после определения протокола

### Управление (геймпад → gptokeyb → клавиши)

| Кнопка | Клавиша | Dashboard | NewSession | ModelSelector | SessionView |
|---|---|---|---|---|---|
| A | Enter | Activate section | Start/Stop record | Select model | — |
| B | Esc | Exit app | Draft/Exit | Back to dash | Back to dash |
| X | X | — | Send prompt | — | — |
| Y | Backspace | — | Clear (confirm) | — | — |
| ⇅ | Up/Down | Navigate focus | Scroll text | Navigate list | Page scroll |
| L2/R2 | PgUp/PgDn | — | — | — | Page scroll |

---

## Что готово

✅ Модульная архитектура (6 модулей) 
✅ Переиспользуемый компонент VoiceInput  
✅ Dashboard с фокус-навигацией  
✅ ModelSelector (полноэкранный список)  
✅ SessionView (полноэкранный просмотрщик)  
✅ NewSession с голосовым вводом + draft  
✅ PI RPC client (stub для разработки UI)  
✅ Кросс-компиляция aarch64-unknown-linux-gnu (8.3 MB)  
✅ gptokeyb mappings обновлены (d-pad + analog sticks)

---

## Что осталось

❌ **Реальный RPC к PI** — текущий PiRpcClient — stub; нужно определить протокол (WebSocket/Unix socket/HTTP) с pi daemon  
❌ **Ответы PI с вариантами** — AnswerSelector режим (когда PI задаёт вопрос с вариантами)  
❌ **Тест с геймпада на устройстве** — cross-compile прошёл, но нужен тест на Anbernic  
❌ **Persist draft** — черновики пока в памяти; нужен файл на устройстве  
❌ **Валидация визуала на 640×480** — скриншот после деплоя

---

## Шпаргалка для новой сессии

```bash
# Собрать локально (macOS)
cd ~/Projects/PIAssistent/stt-comparator
cargo build

# Кросс-компилировать для Anbernic
cargo zigbuild --release --target aarch64-unknown-linux-gnu

# Скопировать бинарь в stage
cp target/aarch64-unknown-linux-gnu/release/pi-link _stage/pilink/pi-link.aarch64

# Залить на устройство
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 'pkill -9 pi-link'
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
  _stage/pilink/pi-link.aarch64 root@192.168.1.209:/storage/roms/ports/pilink/pi-link.aarch64

# Запустить удалённо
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
```

---

## Ключевые грабли

- **НЕ делать `systemctl restart essway`** — ломает Sway DRM
- **offline-модели НЕ работают с online-ws-server** — нужны streaming-модели
- **`--key=value` одним аргументом** — иначе sherpa-onnx ругается
- **USB-микрофон (plughw:1,0) забирает гаджет** — WiFi вместо USB-CDC-NCM
- **Warmup guard 3 сек** — защита от gptokeyb injestion при старте из ES
