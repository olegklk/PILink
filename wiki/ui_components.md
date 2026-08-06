---
title: UI Components (reusable)
tags: [ui, components, refactor]
related: [[ui_dashboard_layout]], [[model_selector_ui]]
---

# Переиспользуемые UI-компоненты

> Коммит `a146443` (2026-07-24). Рефакторинг: извлечение переиспользуемых
> модулей из inline-кода в `app.rs` / `dashboard.rs`.
>
> Обновление 2026-07-25: CursorList — новый алгоритм скролла, ModelSelector
> упрощен до цветового индикатора курсора.

## Компоненты

| Файл | Компонент | Назначение |
|---|---|---|
| `hint_bar.rs` | `HintBar`, `HintButton` | **Единый** компонент hint bar для всех экранов. Рисует 2px ACCENT-линию-разделитель + тёмный bar с кнопками `[A] Label [B] Back`. Всегда полная ширина, фиксированная высота (HINT_BAR_HEIGHT=36px), всегда прижат к нижнему краю CentralPanel. |
| `cursor_list.rs` | `CursorList` | Generic scrollable список с wrap-around курсором. Принимает closure для рендера строки. Базовый кирпич для ModelSelector. |
| `model_selector.rs` | `ModelSelector` | Построен на `CursorList<Model>`. Список моделей с навигацией ↑/↓. Возвращает `ModelSelectorAction` (None, Select, Cancel). |
| `screen_header.rs` | `ScreenHeader`, `ConnectionDot`, `PulsingDot` | Общий header для всех экранов. Слева — title, справа — connection dot + optional trailing (tokens, status). SessionView header — кастомный: model name (left) + PulsingDot status + tokens + dot (right). |
| `on_screen_keyboard.rs` | `OskState` | Экранная клавиатура для D-pad/analog stick. 5×10 grid. A=select char, Y=⌫, B=back. [[on_screen_keyboard\|Details]]. |
| `project_manager.rs` | `ProjectManager` | Управление проектами: recent list (max 10), default project, персистентность в `~/.pi-link/config.json`. |
| `context_menu.rs` | `ContextMenu`, `MenuItem`, `MenuAction` | Переиспользуемый stateful widget контекстного меню. Хранит cursor, читает клавиатуру из ctx, возвращает Action (None/Selected/Cancelled). Используется ProjectManage (Stop/Open/Remove), SendAsSteerOrFollowUp (Steer/Follow-up/Draft) и InputActions (Clear/Send на экранах ввода). |

## CursorList — алгоритм скролла

**Формула** (абсолютная, пересчитывается каждый кадр):

```
cursor_center_y = (cursor + 0.5) * row_pitch
scroll_offset   = clamp(cursor_center_y - viewport_h / 2, 0, max_scroll)
max_scroll      = max(0, n * row_pitch - viewport_h)
```

Ключевые свойства:
- **Stateless** — offset зависит только от `cursor` и `row_pitch`, нет накопления ошибки.
- **No feedback loop** — `row_pitch` измеряется внутри того же прохода где и рендер.
- `y_start[1] - y_start[0]` scroll-invariant (transform cancels).

**Кеширование pitch**:
- `cached_row_pitch` — расстояние между вершинами двух соседних строк.
- `cached_font_size` — ключ инвалидации; при смене Body-font кеш пересоздаётся автоматически.
- Первый кадр: font-based estimate → render → измерение → кеш.
- Кадр 2+: используем кеш (однопроходный рендер).

**Edge-поведение** (natural clamp):
- Cursor в середине → по центру экрана.
- Cursor у начала/конца → прижимается к верху/низу вьюпорта.
- Wrap-around: offset прыгает с max до 0 за один шаг.

## ModelSelector — визуальные состояния

Упрощена до **цветового индикатора** — без изменения высоты строк и padding:

| Состояние | Цвет текста |
|---|---|
| normal | WHITE |
| selected (текущая модель) | ACCENT_YELLOW |
| cursor (навигация) | ACCENT (cyan) |
| selected + cursor | ACCENT (cursor wins) |

**Преимущества**: одинаковая высота всех строк → формула скролла точная, нет зависимости курсорной строки от смещения соседей.

## Модель состояния подключения

`session.rs` — enum `ModelAvailability<'_>`:

```rust
pub enum ModelAvailability<'a> {
    Connecting { elapsed_secs: f32 },     // handshake (< 10с)
    RelayUnavailable { elapsed_secs: f32 }, // timeout 10с
    Available(&'a [Model]),                // ok
}
```

`PiRpcClient::model_availability()` — точка интеграции с UI.

## Контракт использования (единый паттерн)

Все экраны используют **одинаковый** паттерн рисования HintBar:

```rust
egui::CentralPanel::default().show(ctx, |ui| {
    ScreenHeader::new("Title").draw(ui, rpc);
    ui.add_space(6.0);
    let content_h = ui.available_height() - HINT_BAR_RESERVED;
    ui.allocate_ui(vec2(w, content_h), |ui| { /* main content */ });

    // Push HintBar to panel bottom
    let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
    if remaining > 0.0 {
        ui.add_space(remaining);
    }
    HintBar::show_from_slice(ui, &buttons);
});
```

HintBar сам рисует 2px ACCENT-линию над собой (внутри HINT_BAR_GAP),
поэтому вызывающий код не рисует разделитель вручную.

**Экраны**: Dashboard, ModelSelector, SessionsView, SessionView,
ProjectSelector, KeyboardInput, TextInput, NewSession — все используют
этот единый паттерн.

## Метрики

- Компоненты: 6 файлов (cursor_list, model_selector, screen_header, on_screen_keyboard, project_manager, context_menu)
- Упрощение: убран `Frame`+padding у курсора, убраны `HIGHLIGHT_PADDING_*` для ModelSelector
- Scroll accuracy: нулевой drift (абсолютная формула + измеренный pitch)

## ContextMenu — stateful widget паттерн

```rust
// Создание с начальным курсором
let mut menu = ContextMenu::with_cursor(1);

// show() сам читает клавиатуру из ctx и хранит cursor
let action = menu.show(ctx, "Title", &items, ACCENT, 280.0);

match action {
    MenuAction::Selected(idx) => { /* ... */ }
    MenuAction::Cancelled => { /* ... */ }
    MenuAction::None => {} // ничего не произошло
}
```

Ключевой паттерн: self-owning виджет, который не требует передачи `cursor` или `MenuInputs` снаружи. Вызывающий код только создаёт виджет, вызывает `show()` каждый кадр, и обрабатывает результат.

## InputActions — меню экранов ввода (NewSession / TextInput)

> Обновление 2026-08-01. Заменяет прямые X (Send) и Y (Clear) на экранах ввода
> единым контекстным меню, чтобы на Mac клавиши X / Y / Backspace не
> перехватывались глобальным `handle_keys` во время набора текста.

| Платформа | Клавиша открытия меню | HintBar |
|---|---|---|
| **Mac** | `Tab` | `hint_text()`: `[Tab] Menu [Esc] Back [Q] pgUp [Z] pgDn` |
| **Anbernic** | `Y` | `hint_voice()`: `[A] Rec. [Y] Menu [B] Back [L1] pgUp [R1] pgDn` |

- `Dialog::InputActions { menu, target: InputMenuTarget }` где `target` = `NewSession` | `FollowUp`.
- Пункты: **Clear** (очищает буфер), **Send** (отправляет; для FollowUp при работающем агенте делегирует в `SendAsSteerOrFollowUp`).
- Глобальный флаг `submit` (X) больше не читается на экранах ввода — но остаётся для `Mode::KeyboardInput` (подтверждение пути).
- `clear` (Y/Backspace) на Mac на экранах ввода игнорируется → Backspace редактирует текст, `y` печатается. На Anbernic `Y` открывает меню.

## SessionView Header — multi-zone layout

> Обновление 2026-08-06. Шапка SessionView переделана из однострочной в многозонную.

### Структура шапки

Три колонки, высота `SESSION_HEADER_H` = 140px:

```
┌──────────────┬──────────┬──────────────┐
│ Model Name   │          │ Status   ●   │
│ (char wrap)  │  125x125 │              │
├──────────────┤  image   ├──────────────┤
│ think:med    │          │ tokens/cost  │
│ [A] change   │          │              │
└──────────────┴──────────┴──────────────┘
```

### Зоны

| Зона | Позиция | Интерактивная | Фокус (Tab) | Действие (A) |
|---|---|---|---|---|
| Model name | Left-top | Да | 0 | Открывает ModelSelector |
| Thinking level | Left-bottom | Да | 1 | Вызывает cycle_thinking_level |
| Status + dot | Right-top | Нет | — | — |
| Tokens/cost | Right-bottom | Нет | — | — |
| Status image | Center (square) | Нет | — | — |

### Адаптивный размер шрифта модели

Название модели разбито на два блока:
- **Provider** (например "openrouter") — серым цветом (DIM), 1 строка
- **Model name** — белым цветом, до 2 строк

Размеры шрифтов:
- Provider: `FONTS.ui.dim_size() - 1.0` (~14px)
- Model: `FONTS.ui.main_size() - 2.0` (~16px)

Оба блока центрированы вертикально в ячейке.

Пример:
```
┌──────────────┐
│  openrouter  │  ← DIM, 14px
│   qwen-2.5-  │  ← WHITE, 16px
│    72b-...   │  ← WHITE, 16px (2 строки)
└──────────────┘
```

### Стиль зон

- Border: 2px (`SESSION_HEADER_BORDER_W`), цвет ACCENT
- Focused zone: border цвет ACCENT_YELLOW
- Rounding: 6px (`SESSION_HEADER_ROUNDING`)
- Inner padding: 6px (`SESSION_HEADER_PAD`)

### Разделитель над HintBar

2px ACCENT-линия встроена в `HintBar::show_inner` — рисуется автоматически
над каждым HintBar на всех экранах. Вызывающий код не рисует разделитель вручную.

### ThinkingLevel

```rust
pub enum ThinkingLevel { Off, Minimal, Low, Medium, High, XHigh, Max }
// label(): "think:off", "think:min", "think:low", "think:med", "think:high", "think:xhi", "think:max"
// from_rpc(s): парсит строку из RPC ("off"/"minimal"/"low"/"medium"/"high"/"xhigh"/"max")
```

Обновляется из двух источников:
1. `get_state` response → `data.thinkingLevel` (при handshake и смене модели)
2. `cycle_thinking_level` response → `data.level` (после цикла)

**Подход:** вместо контекстного меню с выбором из списка, используется `cycle_thinking_level` —
однократное нажатие A переключает на следующий доступный уровень. PI сам знает какие уровни
поддерживает текущая модель. Не нужно хранить/отображать список вариантов.

**Цвета thinking в UI:**
| Level | Цвет |
|---|---|
| off | DIM (серый) |
| minimal | rgb(100, 50, 150) (тёмный purple) |
| low | ACCENT_PURPLE |
| medium | ACCENT_GREEN |
| high | ACCENT_YELLOW |
| xhigh | rgb(255, 165, 0) (orange) |
| max | ACCENT_RED |

### Status images — DisplayState (streaming-aware)

Модуль `status_images.rs` загружает PNG из `Images/small_93x124/` через `include_bytes!`.

**Архитектура**: `DisplayState` — real-time enum, обновляется по streaming-событиям.
Отражает не только SessionStatus, но и текущий тип активности агента:

```rust
// Обновляется в handle_message_update:
thinking_start  → Thinking        (thinking_small.png)
text_start      → AssistantText   (assistant_small.png)
toolcall_start("read")  → ToolRead   (reading_small.png)
toolcall_start("bash")  → ToolBash   (debug_small.png)
toolcall_start(other)   → ToolOther  (tools_small.png)

// Terminal states:
agent_end       → Done            (found_it_small.png)
WaitingUserInput → WaitingInput   (waiting_small.png)

// System override:
load_session    → LoadingHistory  (assistant_small.png)
```

**Правило «последовательных вызовов»**: если подряд идут несколько вызовов
одного инструмента (например read → read), статус не меняется — остаётся
ToolRead. Смена наступает только при появлении блока другого типа или
dругого tool call.

| DisplayState | Image | Label | Color |
|---|---|---|---|
| Thinking | thinking_small | "Thinking" | STATUS_WORKING |
| AssistantText | assistant_small | "Responding" | STATUS_WORKING |
| ToolRead | reading_small | "Reading" | STATUS_WORKING |
| ToolBash | debug_small | "Debug" | STATUS_WORKING |
| ToolOther | tools_small | "Tools" | STATUS_WORKING |
| WaitingInput | waiting_small | "Waiting Input" | STATUS_WAITING |
| Done | found_it_small | "Done" | STATUS_DONE |
| **Cancelled** | **debug_small** | **"Cancelled"** | STATUS_DONE |
| LoadingHistory | assistant_small | "Loading…" | STATUS_WORKING |

**Треккинг**: `PiRpcClient` хранит `display_state: DisplayState`, обновляет
в streaming-обработчиках. Call site в `app.rs` вызывает
`DisplayState::resolve(rpc.display_state(), rpc.is_loading_history())`.

**After loading**: после `get_messages` response, `display_state` выводится
из последнего сообщения через `DisplayState::from_last_message()`.

### Навигация

- **Tab** — циклический переход между интерактивными зонами (model → thinking → model…)
- **A** на zone 0 (model) — открывает ModelSelector
- **A** на zone 1 (thinking) — вызывает `cycle_thinking_level` (следующий доступный уровень)
- **A** без фокуса — открывает TextInput (follow-up)
- **B** — снимает фокус (→ zone 0), повторный B — возврат в Dashboard

## Текстовое поле Mac — чёрный фон, заполнение фрейма

> Обновление 2026-08-01. `draw_text_edit_fill(ui, &mut buffer, hint)` —
> свободная функция в `app.rs` для рендера `TextEdit::multiline` на Mac.

- **Цвет**: фон `TEXT_INPUT_BG` (чёрный `rgb(8,8,12)`), текст `WHITE`. В egui 0.29 нет
  `TextEdit::background_color`, поэтому цвет задаётся через `ui.visuals_mut()`:
  `extreme_bg_color` + `widgets.{inactive,active,hovered}.{bg_fill,weak_bg_fill}`.
- **Заполнение**: `desired_rows` вычисляется из живой `available_height` (минус 20px inner
  margin `frame_panel`), `row_h = ui.text_style_height(Body)`. Раньше был фиксированный
  `TEXT_EDIT_DESIRED_ROWS` (=10) → поле занимало только верхнюю часть фрейма.
- Применяется в `Mode::NewSession` (fallback при недоступном STT) и `Mode::TextInput` (`draw_text_input`).
