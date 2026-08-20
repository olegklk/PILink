# PI Link

Полноэкранное Rust + egui приложение для голосового взаимодействия с PI агентом на портативной консоли Anbernic RG35XX Pro.

## 🎯 О проекте

PI Link — это интерфейс для работы с PI (Personal Intelligence) агентом, оптимизированный для использования на портативном устройстве Anbernic RG35XX Pro с управлением через геймпад.

### Ключевые возможности

- 🎮 **Полное управление с геймпада** — навигация, ввод, отправка запросов
- 🎤 **Голосовой ввод** — STT (Speech-to-Text) через sherpa-onnx
- 📝 **Сессии с PI агентом** — создание, просмотр, управление контекстом
- 🎨 **Адаптивный UI** — тёмная тема, крупные элементы для экранного режима
- ⌨️ **Экранная клавиатура** — ввод текста без физической клавиатуры (EN/RU)
- 🔊 **Звуки и тактильная отдача** — фидбек через вибромотор Anbernic

## 🏗️ Архитектура

Проект следует паттерну [Karpathy wiki](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f):

```
Raw Sources (immutable) → Wiki (LLM-maintained) → Schema (AGENTS.md)
```

| Слой | Расположение | Назначение |
|------|--------------|------------|
| **Исходники** | `stt-comparator/src/*.rs`, `TASKS/*.md`, `anbernic_setup.md` | Исходный код и спецификации |
| **Wiki** | `wiki/*.md` | Структурированные знания для LLM-агентов |
| **Schema** | `AGENTS.md` | Инструкции для агентов разработки |

### Компоненты

```
stt-comparator/src/
├── main.rs           — точка входа, eframe run_native
├── app.rs            — App struct, Mode enum, state machine
├── dashboard.rs      — главный экран с фокусируемыми секциями
├── session.rs        — SessionView, PiRpcClient, токены
├── voice_input.rs    — компонент голосового ввода
├── model_selector.rs — выбор модели (cursor ★, wrap-around)
├── project_manager.rs — управление проектами, персистентность
├── on_screen_keyboard.rs — экранная клавиатура EN/RU
├── cursor_list.rs    — переиспользуемый список с курсором
├── context_menu.rs   — контекстные меню
├── hint_bar.rs       — подсказки действий
├── sounds.rs         — звуки и haptics (FF_RUMBLE)
└── theme.rs          — цвета, шрифты, стили
```

### Режимы работы

| Режим | Описание | Активация | Выход |
|-------|----------|-----------|-------|
| **Dashboard** | Главный экран | По умолчанию | B = exit app |
| **NewSession** | Голосовой ввод запроса | A на «+» | X=send, B=draft |
| **SessionView** | Просмотр сессии | A на Last Session | B = dashboard |
| **ModelSelector** | Выбор модели | A на model name | A/B = select |
| **ProjectSelector** | Выбор проекта | Первый экран | A = select |

## 🎮 Управление

| Кнопка | Клавиша | Действие |
|--------|---------|----------|
| A | Enter | Активировать / Start-Stop STT / Select |
| B | Esc | Назад / Exit app |
| X | X | Send (NewSession) |
| Y | Backspace | Clear (с подтверждением) |
| ⇅ / Sticks | Up/Down | Навигация / Scroll |
| L2/R2 | PgUp/PgDn | Page scroll в SessionView |

## 🛠️ Технологии

- **Язык**: Rust (edition 2021)
- **UI**: eframe + egui 0.29
- **STT**: sherpa-onnx (WS streaming)
- **Цель**: `aarch64-unknown-linux-gnu` (Anbernic RG35XX Pro, ROCKNIX)
- **Сборка**: `cargo zigbuild --release`

## 🚀 Быстрый старт

### Локальный запуск (macOS/Linux)

```bash
cd stt-comparator
cargo run --release
```

### Отладка в VSCode

Используйте конфигурацию CodeLLDB с `launch.json` в корне проекта.

### Деплой на Anbernic

```bash
# Автоматический деплой (USB или WiFi)
./pi-deploy

# Или вручную через scp
scp -i ~/.ssh/id_ed25519_anbernic \
    target/aarch64-unknown-linux-gnu/release/pi-link \
    root@192.168.1.209:/storage/roms/ports/pilink/
```

Подробнее: [`wiki/anbernic_deploy.md`](wiki/anbernic_deploy.md), [`wiki/pi_deploy_function.md`](wiki/pi_deploy_function.md)

## 📚 Документация

### Для разработчиков

- **[AGENTS.md](AGENTS.md)** — инструкции для LLM-агентов, архитектура wiki
- **[wiki/index.md](wiki/index.md)** — навигатор по всей документации

### Основные разделы wiki

#### Устройство
- [`device_cheatsheet.md`](wiki/device_cheatsheet.md) — SSH, IP, пути, кнопки
- [`anbernic_deploy.md`](wiki/anbernic_deploy.md) — деплой на Anbernic
- [`anbernic_troubleshooting.md`](wiki/anbernic_troubleshooting.md) — диагностика

#### Архитектура
- [`pi_link_architecture.md`](wiki/pi_link_architecture.md) — модули, режимы, транспорт
- [`pi_rpc_protocol.md`](wiki/pi_rpc_protocol.md) — RPC команды, события, PTY, JSONL
- [`rpc_client_implementation.md`](wiki/rpc_client_implementation.md) — PiRpcClient детали
- [`typescript_relay.md`](wiki/typescript_relay.md) — TypeScript relay (PI SDK)

#### UI компоненты
- [`ui_components.md`](wiki/ui_components.md) — HintBar, CursorList, ScreenHeader
- [`on_screen_keyboard.md`](wiki/on_screen_keyboard.md) — экранная клавиатура
- [`model_selector_ui.md`](wiki/model_selector_ui.md) — выбор модели
- [`project_selector_ui.md`](wiki/project_selector_ui.md) — выбор проекта
- [`session_view_header.md`](wiki/session_view_header.md) — заголовок сессии

#### Запуск и отладка
- [`system_startup.md`](wiki/system_startup.md) — запуск системы, dispatcher, relay
- [`session_view_debug.md`](wiki/session_view_debug.md) — диагностика SessionView
- [`session_view_failure_modes.md`](wiki/session_view_failure_modes.md) — 8 режимов сбоя

## 📋 Задачи проекта

| # | Задача | Статус |
|---|--------|--------|
| 1 | Тест навигации с геймпада | PENDING |
| 2 | Тест NewSession (голосовой ввод) | PENDING |
| 3 | Тест ModelSelector | PENDING |
| 4 | Persist draft (черновики в файл) | PENDING |
| 5 | Реальный PI RPC клиент | ✅ IN PROGRESS |
| 6 | AnswerSelector (ответы PI) | PENDING |

Полный список: [`TASKS/INDEX.md`](TASKS/INDEX.md)

## 🎨 Цветовая схема

- **Фон**: `(18, 20, 28)` — тёмный
- **Акцент**: `(251, 191, 36)` — жёлтый (фокус)
- **Статусы сессий**:
  - Working: `(59, 130, 246)` — синий
  - Waiting: `(168, 85, 247)` — пурпурный
  - Done: `(34, 197, 94)` — зелёный

## 📦 Структура проекта

```
/workspace/
├── stt-comparator/       # Основное приложение (Rust + egui)
│   ├── src/             # Исходный код
│   └── Cargo.toml       # Зависимости
├── wiki/                # Документация (wiki pattern)
│   ├── index.md         # Навигатор
│   └── *.md             # Страницы wiki
├── TASKS/               # Спецификации задач
│   └── INDEX.md         # Список задач
├── _stage/              # Stage-артефакты (билды, relay)
├── Fonts/               # Шрифты (Montserrat, Unifontex)
├── Images/              # Изображения для UI
├── AGENTS.md            # Schema для LLM-агентов
├── anbernic_setup.md    # Настройка устройства (raw source)
└── README.md            # Этот файл
```

## 🔧 Требования к сборке

```bash
# Целевая платформа
rustup target add aarch64-unknown-linux-gnu

# Для кросс-компиляции
cargo install cargo-zigbuild

# Сборка
cargo zigbuild --release --target aarch64-unknown-linux-gnu
```

## 📝 Лицензия

[Укажите лицензию]

## 🤝 Contributing

Перед началом работы ознакомьтесь с:
1. [`AGENTS.md`](AGENTS.md) — правила для агентов
2. [`wiki/index.md`](wiki/index.md) — структура знаний
3. [`TASKS/INDEX.md`](TASKS/INDEX.md) — текущие задачи

---

**Последнее обновление**: 2026-08-20  
**Ветка**: `develop`  
**Устройство**: Anbernic RG35XX Pro (ROCKNIX, aarch64)
