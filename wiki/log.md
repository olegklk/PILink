---
title: Wiki Log
tags: [log, meta]
---

# Wiki Log

> Хронология событий wiki: ingest, query, lint, commit.
> Append-only, новые записи — сверху.
>
> Формат: `## [YYYY-MM-DD] event | subject`

---

## [2026-07-25] fix | CursorList scroll drift — absolute formula + measured pitch

**Проблема:** При длительной навигации ↑/↓ накапливалась ошибка скролла, курсор уходил за пределы экрана. Плюс при каждом нажатии — осцилляция (список прыгал туда-сюда).

**Корни:**
1. Формула `cursor * assumed_row_h` — расхождение с реальной высотой виджета.
2. `ui.cursor().min.y` внутри ScrollArea = viewport-координата → feedback loop.

**Решение:**
- Формула абсолютная: `(cursor + 0.5) * row_pitch`, пересчёт каждый кадр.
- Pitch = `y_start[1] - y_start[0]` (scroll-invariant, меряется в том же проходе).
- Кешируется с инвалидацией по изменению Body font size.
- ModelSelector упрощён: курсор = cyan текст (ACCENT) вместо background + padding.

**Преимущества:** null drift, O(1), нет feedback loop.

**Файлы:** `cursor_list.rs`, `model_selector.rs`

---

## [2026-07-24] restructure | Wiki rebuilt following Karpathy pattern

**Что сделано:**
- Перестроена wiki по концепции из [Karpathy's gist](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f)
- 3 слоя: raw sources (immutable) → wiki (agent-maintained) → schema (AGENTS.md)
- index.md — навигация + метрики + table of frequent questions
- device_cheatsheet.md — 80 строк вместо 860 (~10× экономия токенов)
- Добавлены: pi_rpc_protocol.md, pi_link_architecture.md, rpc_client_implementation.md

**Экономия токенов:**
- Было: агент читал `anbernic_setup.md` (860 строк) каждый раз
- Стало: `wiki/index.md` (80 строк) + нужная страница (100-150 строк) = ~180-230 строк
- Прогноз: **5-10×** меньше токенов на типичный запрос

**Установка:**
- Obsidian 1.12.7 устанавливается через brew (в фоне)
- Schema (AGENTS.md) обновлён с инструкциями для агента

---

## [2026-07-24] init | Initial wiki created

**Что сделано:**
- Создана папка `wiki/` в корне проекта
- Созданы первичные wiki страницы:
  - `index.md` — главный index
  - `pi_rpc_protocol.md` — перенесено из anbernic_setup.md §10
  - `pi_link_architecture.md` — архитектурный обзор
  - `tasks.md` — обзор задач

**Причина:**
- Пользователь заметил: anbernic_setup.md стал слишком большим (860 строк)
- Задача: оставить в anbernic только то, что связано с устройством
- Остальное — в wiki структуру

---

## [2026-07-23] commit | Task 05 completed

**Коммит:** `06e1d62 fix(ui): Pin hint bar to bottom edge + center + button + real model init`

**Что сделано:**
- Hint bar прижат к нижнему краю (не сразу под кнопкой)
- Кнопка [+] центрирована
- Model/Token показываются только после handshake (не placeholders)

---

## [2026-07-23] commit | ModelSelector UI overhaul

**Коммит:** `83760bc ui(task05): Dashboard sizing + ModelSelector cursor nav + bigger hints`

**Что сделано:**
- ModelSelector: разделение `selected` (★) и `cursor` (→)
- Wrap-around навигация
- Auto-scroll с курсором в центре

---

## [2026-07-23] commit | PTY relay fix

**Коммит:** `986fd18 fix(task05): PTY relay, auto-init models, Mac text fallback`

**Что сделано:**
- PI daemon требует PTY (не pipe) — написан PTY relay на Python
- Авто-handshake при коннекте (get_state + get_available_models)
- Mac fallback: text input если STT недоступен

---

## [2026-07-23] commit | Real PiRpcClient

**Коммит:** `3ddfd74 feat(task05): Real PI RPC client with JSONL over TCP`

**Что сделано:**
- Заменён stub PiRpcClient на реальную реализацию
- JSONL over TCP (через PTY relay на Mac)
- Streaming text_delta → Session
- Agent_settled → Done
- Auto-reconnect

---

## [2026-07-22] project | PI Link branding

**Что сделано:**
- Ребрендинг STT-порта в «PI Link»
- Оставлена только int8-модель для STT

---

*End of log*

## [2026-07-24] feat | Two-phase loading indicator

- `ModelAvailability` теперь имеет 2 фазы: `ConnectingRelay` и `StartingPi`
- ASCII-спиннер (`|/-\` вращается) показывается во время ожидания подключения к PI
- Текст меняется: "Connecting to PI relay" → "Starting PI daemon [Ns]"
- `SPINNER_GLYPHS` и `SPINNER_FPS` в theme.rs
- Функции `draw_loading_area()` и `animate_spinner()` в app.rs
- Таймаут увеличен до 15 сек (PI daemon стартует ~8s на macOS)

## [2026-07-24] fix | ModelSelector scroll offset (Pixel font issue)

**Проблема:**
При входе в ModelSelector после подключения PI (из Dashboard) список моделей был пустой.
При входе в ModelSelector до подключения — всё работало.

**Причина:**
`MODEL_SELECTOR_ROW_H = 22.0` (захардкожено), но реальная высота строки Press Start 2P ≈ 14-15px.
При `cursor=231`: `scroll_offset = (231 - 8) × 22 = 4906px`
Реальная высота контента ≈ 277 × 15 ≈ **4155px**
**4906 > 4155** → ScrollArea улетает за пределы → пустота.

**Фикс:**
1. Измерение реальной высоты строки через `ui.fonts()` перед расчётом offset
2. Clamp `scroll_offset` по `content_size_y` (измерено после рендера)
3. Поле `content_size_y: f32` в `CursorList` для отслеживания реальной высоты

**Файлы:** `cursor_list.rs` — добавлено измерение + clamp

## [2026-07-24] refactor | HintBar + retro pixel font

- Extracted hint bar into reusable `HintBar` component (`src/hint_bar.rs`)
- Added "Press Start 2P" pixel font (Latin + Cyrillic)
- All four modes (Dashboard, ModelSelector, SessionView, NewSession) share the widget
- Built-in button sets: `HINT_NAVIGATE`, `HINT_SELECT_BACK`, `hint_scroll_back`, `HINT_VOICE`, `HINT_TEXT`
- Retro console colour palette with cyan accent

## [2026-07-24] refactor | UI component decomposition (a146443)

- **CursorList<T>** — generic scrollable list, wrap-around cursor
- **ModelSelector** — built on CursorList, renders list of models
- **ScreenHeader**, **ConnectionDot**, **PulsingDot** — unified header on all screens
- **ModelAvailability** enum in session.rs (Connecting/RelayUnavailable/Available)
- **Handshake tracking**: `first_poll_at`, `models_handshake_done`, 10s timeout
- All 4 modes now render ScreenHeader consistently top-right with connection dot
- Refactored draw_model_selector, draw_session_view, draw_header
- ~200 lines of inline code extracted from app.rs, ~30 magic constants removed
- New wiki page `ui_components.md`

## [2026-07-24] style | HintBar + Press Start 2P font (4680ab4)

- Reusable HintBar widget, built-in button sets
- Press Start 2P pixel font embedded, supports Latin+Cyrillic
- All magic constants centralized in theme.rs with documented names
- FONT_TITLE=12, FONT_HINT=16, HINT_BAR_HEIGHT=48

