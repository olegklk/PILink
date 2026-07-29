---
title: UI Dashboard Layout
tags: [ui, dashboard, layout, hint-bar, font]
related: [[model_selector_ui]], [[pi_link_architecture]]
---

# UI Dashboard Layout

> Коммиты `83760bc`, `06e1d62` (2026-07-23–24) + HintBar refactor (2026-07-24).

## Шрифт

**Ithaca** (`Ithaca-LVB75.ttf`, OFL) — основной Proportional + Monospace шрифт (с 2026-07-29).
**Press Start 2P** (Google Fonts) — fallback (retro pixel font).

- Пути: `assets/fonts/Ithaca-LVB75.ttf`, `assets/fonts/PressStart2P-Regular.ttf`
- Загружаются в `main.rs`; оба шрифта регистрируются в `egui::FontDefinitions`, Ithaca первым в `Proportional`/`Monospace`, Press Start 2P — вторым fallback.
- Исходник шрифта Ithaca лежит в `Fonts/ithaca-font/` (вне проекта `stt-comparator/`).

### Базовый размер шрифта (font scaling)

- `theme::ActiveFont` enum (Ithaca, PressStart2P) + `ACTIVE_FONT` const — активный шрифт.
- `font_base_size(ActiveFont)` — **словарь базовых размеров** (const fn, источник истины).
- `font_base_size_by_name(&str)` — runtime словарь по имени строки (ключ=имя шрифта).
- `FONT_BASE` — базовый размер активного шрифта; `SCALE = FONT_BASE / 12.0` (12.0 = ссылочный базис, для которого были настроены Press Start 2P размеры).
- Все `FONT_*` константы (`FONT_TITLE`, `FONT_BODY`, …, `FONT_KEYBOARD_SPECIAL`) вычисляются как `scaled(ref_val) = ref_val * SCALE` — остаются `pub const`, места использования **не меняются**.
- Чтобы сменить шрифт: `theme::ACTIVE_FONT = ActiveFont::…`; чтобы изменить базовый размер шрифта — `font_base_size`. `main.rs` берёт имя шрифта из `ACTIVE_FONT.name()`, так что регистрация шрифта и базовый размер синхронизированы.

### Glyph scaling (служебные символы)

Глифы (↑↓←→, ❯, ⎾, ★, ▶) рендерятся визуально крупнее букв и растут диспропорционально при смене базового размера, поэтому масштабируются с **половиной роста**: `GLYPH_SCALE = 1.0 + (SCALE - 1.0) * 0.5`.

- `glyph_scaled(ref) = ref * GLYPH_SCALE` (const fn).
- `FONT_GLYPH_BODY`, `FONT_GLYPH_SMALL`, `FONT_GLYPH_HINT` — glyph-эквиваленты текстовых размеров.
- `is_glyph_key(&str) -> bool` — детектит стрелки/утилитарные глифы в строке ключа.
- Места применения: `hint_bar.rs` (`[↑↓]` ключ — glyph-размер если `is_glyph_key`), `app.rs` (`❯` user, `⎾` tool, а также селектор проектов: `→`/`★`), `model_selector.rs` (префикс `★`/`→`/`▶` отделён от текста модели в две метки).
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
