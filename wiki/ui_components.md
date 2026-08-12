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

## Связанные wiki-страницы

- [[context_menu]] — ContextMenu widget + InputActions
- [[session_view_header]] — SessionView multi-zone header layout
- [[voice_input]] — VoiceInput STT timeout + layout + send fix
