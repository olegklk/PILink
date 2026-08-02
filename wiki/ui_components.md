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
| `hint_bar.rs` | `HintBar`, `HintButton` | Прижатый книзу bar с подсказками кнопок. Принимает массив кнопок, рисует `[A] Label [B] Back`. Всегда полная ширина, фиксированная высота. |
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

## Контракт использования

```rust
egui::CentralPanel::default().show(ctx, |ui| {
    ScreenHeader::new("Title").draw(ui, rpc);
    ui.add_space(6.0);
    let content_h = ui.available_height() - HINT_BAR_RESERVED;
    ui.allocate_ui(vec2(w, content_h), |ui| { /* main content */ });
    HintBar::show_from_slice(ui, &HINT_NAVIGATE);
});
```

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
