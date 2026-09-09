# PI Link — Task Index

Проект PI Link: полноэкранное Rust+egui приложение на Anbernic RG35XX Pro (ROCKNIX, aarch64) для голосового взаимодействия с PI агентом.

## Архитектура (актуальна на 2026-07-23)

### Модули

```
src/                    2057 строк
├── main.rs        33   — точка входа, eframe run_native
├── app.rs         565  — App struct, Mode enum, state machine, key dispatch, диалоги
├── theme.rs       68   — цвета (BG, PANEL_BG, ACCENT_*), шрифты, frame helpers
── stt.rs         620  — SttEngine: sherpa-onnx WS + arecord + streaming recognition
├── voice_input.rs 268  — VoiceInput: переиспользуемый компонент голосового ввода
├── session.rs     240  — Session, Model, TokenUsage, PiRpcClient (stub)
└── dashboard.rs   263  — Dashboard с фокусируемыми секциями
```

### Режимы (Mode enum в app.rs)

| Режим | Описание | Активация | Выход |
|---|---|---|---|
| Dashboard | Главный экран | По умолчанию | B = exit app |
| NewSession | Голосовой ввод запроса | A на «+» | X=send, B=draft |
| SessionView | Просмотр сессии | A на Last Session | B = dashboard |
| ModelSelector | Выбор модели | A на model name в шапке | A/B = dashboard |

### Ключевые типы

- **`PiRpcClient`** (session.rs): state (Connecting→Connected), current_model, available_models, token_usage, current_session: Option<Session>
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

### git

- Ветка: `develop`
- Последний коммит: `9524c0d` — "Modular architecture: dashboard, modes, VoiceInput, PI RPC stub"
- Remote: `origin/main`

---

## Задачи

| # | Задача | Файл | Статус |
|---|---|---|---|
| 1 | Тест навигации с геймпада | `01-gamepad-navigation-test.md` | PENDING |
| 2 | Тест NewSession (голосовой ввод) | `02-new-session-test.md` | PENDING |
| 3 | Тест ModelSelector | `03-model-selector-test.md` | PENDING |
| 4 | Persist draft (черновики в файл) | `04-persist-draft.md` | PENDING |
| 5 | Реальный PI RPC клиент | `05-real-rpc-client.md` | **IN PROGRESS** — PiRpcClient + relay реализованы |
| 6 | AnswerSelector (ответы PI) | `06-answer-selector.md` | **DONE** (2026-09-09, см. [[../wiki/answer_selector_ui]]) |
