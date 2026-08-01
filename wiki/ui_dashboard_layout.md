---
title: UI Dashboard Layout
tags: [ui, dashboard, layout, hint-bar, font, FontFamilyDef, FontSizeRole]
related: [[model_selector_ui]], [[pi_link_architecture]]
---

# UI Dashboard Layout

> Обновлено: 2026-08-01 — FontFamilyDef + FontSizeRole система.

## Архитектура шрифтов

Три семейства шрифтов, каждое со своим `base_size`:

| Семейство | Шрифт | `base` | egui Name | Назначение |
|---|---|---|---|---|
| **UI** | F77 Minecraft | 16.0 | `UiFont` | UI chrome: hint bar, dashboard, selector, keyboard |
| **HEADING** | Ithaca | 16.0 | `UiHeadingFont` | Заголовки: screen-header, dialog title |
| **MSG** | HomeVideo | 16.0 | `msg_regular` | Тело сообщений: assistant/user/tool/system |
| **MSG_BOLD** | HomeVideoBold | 16.0 | `msg_bold` | Bold в сообщениях (`**strong**`) |
| **MSG_HEADING** | HomeVideoBold | 16.0 | `msg_heading` | Заголовки в markdown (`# H1`) |

### FontSizeRole — коэффициенты

Каждая роль — это множитель `ref / 12.0`, где 12.0 = базис Press Start 2P.
Конечный размер = `FontFamilyDef.base * role.mult()`.

| Роль | mult | Значение (base=16) | Где используется |
|---|---|---|---|
| **Body** | 1.0 | 16.0 | `font_body`, `font_glyph_small`, тело сообщений, selector labels |
| **Small** | 11/12 ≈ 0.917 | 14.67 | `font_small`, `session_row_font_size`, `font_keyboard_special`, hint-bar keys |
| **Micro** | 10/12 ≈ 0.833 | 13.33 | `font_micro` — muted text |
| **Title** | 1.0 | 16.0 | `font_title` — UI section title (backward compat) |
| **Heading** | 18/12 = **1.5** | **27.0** | `font_headline` — **screen-header, dialog title, model-selector header** |
| **Hint** | 14/12 ≈ 1.167 | 18.67 | `font_hint`, `font_keyboard`, `font_text_input`, `font_glyph_hint` |
| **Huge** | 24/12 = 2.0 | 32.0 | `font_huge` — [+] button |
| **Keycap** | 11/12 ≈ 0.917 | 14.67 | `font_keyboard_special` — отдельный от Small для будущей расцепки |
| **KeycapGlyph** | 13/12 ≈ 1.083 | 17.33 | `font_glyph_body` — стрелки ❯ ↑↓ в UI |
| **InputText** | 14/12 ≈ 1.167 | 18.67 | `font_text_input` — поле ввода |
| **Code** | 1.0 | 16.0 | Code blocks в сообщениях (Monospace) |

### Как заменить шрифт

1. Положить TTF в `assets/fonts/`
2. Обновить `include_bytes!` в `main.rs`
3. Обновить `base_size` в `FontFamilyDef` (theme.rs) если шрифт рендерится крупнее/меньше
4. Все `FONT_*` константы пересчитываются автоматически

### FontId хелперы (theme.rs)

```rust
ui_font_id(Role)           // UI font (F77Minecraft)
heading_font_id(Role)      // Heading font (Ithaca) — для screen_header, dialogs
msg_font_id(Role)          // Message regular (HomeVideo)
msg_font_id_bold(Role)     // Message bold (HomeVideoBold)
```

## Подсказки — HintBar

Единый переиспользуемый компонент `HintBar` (`src/hint_bar.rs`).
Все четыре режима (Dashboard, NewSession, SessionView)
используют один и тот же виджет с одинаковым стилем.

### Built-in button sets

| Set | Кнопки | Режим |
|---|---|---|
| `HINT_NAVIGATE` | ↑↓ · A · B | Dashboard |
| `hint_scroll_back(n,m)` | ↑↓ · B | SessionView |
| `HINT_TEXT` | X · Y · B | NewSessionText input |

## Файлы

- `src/hint_bar.rs` — `HintBar`, `HintButton`, built-in sets
- `src/dashboard.rs` — Dashboard layout (uses HintBar)
- `src/app.rs` — SessionView / NewSession; `render_message`, `render_markdown` — session message rendering
- `src/theme.rs` — `FontFamilyDef`, `FontSizeRole`, `UI`, `HEADING`, `MSG` + все FONT_* константы
- `src/main.rs` — загрузка TTF в `egui::FontDefinitions` для трёх семейств
- `src/screen_header.rs` — заголовки экранов (uses `heading_font_id(FontSizeRole::Heading)`)
