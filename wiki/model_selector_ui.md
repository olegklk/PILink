---
title: ModelSelector UI
tags: [ui, selector, cursor]
related: [[ui_dashboard_layout]], [[pi_link_architecture]]
---

# ModelSelector UI

> Коммит `83760bc` (2026-07-23): полная переработка навигации по модели.

## Проблема (было)

Кнопки up/down перемещали фокус (selected), а не курсор. Список не скроллился к центру.

## Решение (стало)

Два независимых указателя:
- **`selected`** (★) — текущая активная модель (всегда подсвечивается жёлтым)
- **`cursor`** (→) — куда указывает пользователь (движется клавишами ⇅)

## Навигация

| Клавиша | Действие |
|---|---|
| ↑ / ↓ | Двигает `cursor` (→). Wrap-around: 0 → N-1 → 0. |
| A (Enter) | Применяет выбор: `selected = cursor`. Возврат в Dashboard. |
| B (Esc) | Отмена без изменений. Возврат в Dashboard. |

## Auto-scroll с курсором в центре

Вычисляется `scroll_offset` чтобы `cursor` был в видимой области:
- Когда cursor далеко от края — список скроллится так, чтобы cursor был в центре
- При приближении к верху списка — верхний край фиксируется у верха, cursor доходит до него
- При приближении к низу — нижний край фиксируется, cursor доходит до него
- Wrap-around: cursor прыгает на другой конец списка

```rust
let scroll_offset = if n <= visible_rows {
    0.0
} else if cursor < half {
    0.0 // pin to top
} else if cursor > n - (visible_rows - half) {
    (n - visible_rows) as f32 * row_h // pin to bottom
} else {
    (cursor as f32 - half as f32) * row_h // cursor in center
};
```

## Визуализация

```
┌─ ModelSelector ──────────────────┐
│ ★ openrouter/qwen/qwen3.7-plus   │ ← жёлтый = selected
│ → openai/gpt-4o                   │ ← белый + фон = cursor
│   openai/o3-mini                  │
│   google/gemini-2.5-pro           │
│   google/gemini-2.5-flash         │
└──────────────────────────────────┘

Навигация:  А = применить  B = назад
```

## Per-project model (сохранение модели для проекта)

> Обновлено 2026-08-03.

При выборе модели в Dashboard или SessionView, текущая модель сохраняется как дефолтная для активного проекта:

```rust
// app.rs — после set_model()
if let Some(path) = project_manager.current_project_path() {
    project_manager.set_model_for_project(path, &model.provider, &model.model);
}
```

При подключении к проекту (`connect_by_cwd`) восстанавливается сохранённая модель:
- `schedule_model_restore()` — lookup в `project_manager.model_for_project(path)`
- `pending_model_restore: Option<Model>` — ждёт завершения handshake
- В `update()`: после `rpc.poll()`, если handshake завершён → `set_model(saved)`

Персистентность: `~/.pi-link/config.json` → `"project_models": { "/path": "provider:model" }`.

## Доступ из SessionView

> Обновлено 2026-08-03.

Tab в SessionView открывает ModelSelector (без возврата в Dashboard). После выбора модели — возврат в SessionView. Флаг `model_selector_from_session: bool` контролирует куда возвращаться.

HintBar SessionView: `[A] Text [Tab] Model [B] Back [Q] pgUp [Z] pgDn`.

## Файлы

- `stt-comparator/src/app.rs` — `draw_model_selector()` + handle_keys() + per-project save/restore
- `stt-comparator/src/theme.rs` — `SECTION_FOCUS_BG` для подсветки
- `stt-comparator/src/project_manager.rs` — `set_model_for_project()`, `model_for_project()`, `json_str_map()`
