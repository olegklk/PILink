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
| `screen_header.rs` | `ScreenHeader`, `ConnectionDot`, `PulsingDot` | Общий header для всех экранов. Слева — title, справа — connection dot + optional trailing (tokens, status). |
| `on_screen_keyboard.rs` | `OskState` | Экранная клавиатура для D-pad/analog stick. 5×10 grid. A=select char, Y=⌫, B=back. [[on_screen_keyboard\|Details]]. |
| `project_manager.rs` | `ProjectManager` | Управление проектами: recent list (max 10), default project, персистентность в `~/.pi-link/config.json`. |
| `context_menu.rs` | `ContextMenu`, `MenuItem`, `MenuAction` | Переиспользуемый stateful widget контекстного меню. Хранит cursor, читает клавиатуру из ctx, возвращает Action (None/Selected/Cancelled). Используется ProjectManage (Stop/Open/Remove) и SendAsSteerOrFollowUp (Steer/Follow-up/Draft). |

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
