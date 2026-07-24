---
title: UI Dashboard Layout
tags: [ui, dashboard, layout, hint-bar, font]
related: [[model_selector_ui]], [[pi_link_architecture]]
---

# UI Dashboard Layout

> Коммиты `83760bc`, `06e1d62` (2026-07-23–24) + HintBar refactor (2026-07-24).

## Шрифт

**Press Start 2P** (Google Fonts) — pixel/retro шрифт, Latin + Cyrillic.
- Путь: `assets/fonts/PressStart2P-Regular.ttf`
- Загружается в `main.rs` как единственный Proportional + Monospace фонт.
- Размеры адаптированы под pixel-сетку:

| Константа | Размер | Применение |
|---|---|---|
| `FONT_TITLE` | 16px | Заголовки, модель, токены |
| `FONT_BODY` | 12px | Основной текст |
| `FONT_SMALL` | 10px | Статусы |
| `FONT_HINT` | 10px | Hint bar |
| `FONT_HUGE` | 32px | Кнопка [+] (new session) |

## Подсказки — HintBar

Единый переиспользуемый компонент `HintBar` (`src/hint_bar.rs`).
Все четыре режима (Dashboard, ModelSelector, SessionView, NewSession)
используют один и тот же виджет с одинаковым стилем.

```rust
// 1. Зарезервировать место под контент
let content_h = ui.available_height() - HINT_BAR_RESERVED;
ui.allocate_ui(vec2(w, content_h), |ui| { /* main content */ });

// 2. Отрендерить bar в оставшемся пространстве
HintBar::show_from_slice(ui, &HINT_SELECT_BACK);
```

### Константы

| Constant | Value | Purpose |
|---|---|---|
| `HINT_BAR_HEIGHT` | 48px | Высота бара |
| `HINT_BAR_GAP` | 6px | Отступ от контента |
| `HINT_BAR_RESERVED` | 54px | `HEIGHT + GAP` |

### Built-in button sets

| Set | Кнопки | Режим |
|---|---|---|
| `HINT_NAVIGATE` | ↑↓ · A · B | Dashboard |
| `HINT_SELECT_BACK` | A · B | ModelSelector |
| `hint_scroll_back(n,m)` | ↑↓ · B | SessionView |
| `HINT_VOICE` | A · X · Y · B | NewSession (голос) |
| `HINT_TEXT` | X · Y · B | NewSession (текст) |

### Рендер на экране

```
┌─────────────────────────────────────────────────────┐
│  ● anthropic/claude-sonnet-4    42k/200k 0.12$    │ ← Header
─────────────────────────────────────────────────────┤
│  Last Session                                        │
│  "What is the capital of France?"                   │
│  ● Done                                              │
├─────────────────────────────────────────────────────┤
│  [+]                                                 │
└──────────────────────────────────────────────────────┘
   [↑↓] Navigate  [A] Select  [B] Exit               ← HintBar
```

## Файлы

- `src/hint_bar.rs` — `HintBar`, `HintButton`, built-in sets
- `src/dashboard.rs` — Dashboard layout (uses HintBar)
- `src/app.rs` — ModelSelector / SessionView / NewSession (uses HintBar)
- `src/theme.rs` — цвета, размеры шрифтов под pixel-font
- `src/main.rs` — загрузка шрифта в `eframe::run_native` closure
- `src/voice_input.rs` — убраны дублирующие подсказки (теперь в HintBar)

## Text fallback на Mac

Если STT (sherpa-onnx) недоступен → VoiceInput показывает `TextEdit` поле
вместо голосового ввода. Hint bar переключается на `HINT_TEXT` набор.
