---
title: UI Dashboard Layout
tags: [ui, dashboard, layout, hint-bar, font, FontConfig, FontSpec]
related: [[model_selector_ui]], [[pi_link_architecture]]
---

# UI Dashboard Layout

> Обновлено: 2026-08-05 — Font system v2: FontConfig с per-context scales.

## Архитектура шрифтов (v2)

Четыре независимые группы шрифтов, каждая со своими файлами и масштабами.
Чтобы заменить шрифт: (1) положить TTF в `assets/fonts/`, (2) обновить `include_bytes!` в `main.rs`, (3) подправить `base` в `FontSpec`, (4) при необходимости подстроить `scale` множители.

### Структура

```
FontConfig (theme::FONTS)
├── msg: MsgFonts         — session history (regular/bold/italic + per-type scales)
├── ui: UiFonts           — app chrome (one font, main/dim scales)
├── header: HeaderFonts   — screen headers (one font, one scale)
└── hint_bar: HintBarFonts — hint bar (one font, key/label scales)
```

### FontSpec

```rust
struct FontSpec { family: &'static str, base: f32 }
// family — ключ egui FontFamily::Name
// base   — базовый пиксельный размер (при scale=1.0)
```

### MsgFonts — session history

| Поле | Тип | Default | Назначение |
|---|---|---|---|
| `regular` | FontSpec | `"msg_regular"`, 16.0 | Основной шрифт сообщений |
| `bold` | FontSpec | `"msg_bold"`, 16.0 | Bold (`**strong**`) |
| `italic` | FontSpec | `"msg_regular"`, 16.0 | Italic (fallback to regular) |
| `user` | f32 | 1.0 | User message body + ❯ prefix |
| `assistant` | f32 | 1.0 | Assistant markdown body |
| `tool` | f32 | 0.85 | Tool result text |
| `system` | f32 | 0.85 | System messages (⚙ tool calls) |
| `thinking` | f32 | 0.85 | Thinking blocks |
| `table` | f32 | 1.0 | Table cells |
| `code` | f32 | 0.85 | Code blocks (× ui.font.base!) |
| `heading_h1` | f32 | 1.4 | Markdown # H1 (× bold.base) |
| `heading_h2` | f32 | 1.2 | Markdown ## H2 |
| `heading_h3` | f32 | 1.1 | Markdown ### H3 |

> **Note:** `code` умножает `ui.font.base`, т.к. code blocks используют `FontFamily::Monospace` = UI font.

### UiFonts — app chrome

| Поле | Default | Назначение |
|---|---|---|
| `font` | `"UiFont"`, 18.0 | F77 Minecraft |
| `main` | 1.0 (18px) | Project names, session names, dialog text, keyboard |
| `dim` | 0.85 (15.3px) | Paths, muted secondary text, dates |

### HeaderFonts — screen headers

| Поле | Default | Назначение |
|---|---|---|
| `font` | `"UiHeadingFont"`, 20.0 | Ithaca |
| `scale` | 1.35 (27px) | Screen header titles |

Headers используют один шрифт — не переключаются на bold/italic.

### HintBarFonts — hint bar

| Поле | Default | Назначение |
|---|---|---|
| `font` | `"UiFont"`, 18.0 | По умолчанию тот же что UI |
| `key` | 1.0 (18px) | Key brackets [A], [↑↓] |
| `label` | 1.0 (18px) | Label text (Select, Back) |

Можно задать совершенно другой шрифт для HintBar.

### Default pixel sizes

| Context | Formula | px |
|---|---|---|
| Message body (user/asst) | msg.regular.base × 1.0 | 16.0 |
| Tool / system / thinking | msg.regular.base × 0.85 | 13.6 |
| Code blocks | ui.font.base × 0.85 | 15.3 |
| Markdown H1 | msg.bold.base × 1.4 | 22.4 |
| Markdown H2 | msg.bold.base × 1.2 | 19.2 |
| Markdown H3 | msg.bold.base × 1.1 | 17.6 |
| UI main | ui.font.base × 1.0 | 18.0 |
| UI dim | ui.font.base × 0.85 | 15.3 |
| Header | header.font.base × 1.35 | 27.0 |
| HintBar key/label | hint_bar.font.base × 1.0 | 18.0 |

### Использование

```rust
// Session history
FONTS.msg.regular.font_id(FONTS.msg.user)       // user message
FONTS.msg.regular.font_id(FONTS.msg.assistant)   // assistant body
FONTS.msg.bold.font_id(FONTS.msg.heading_h1)     // markdown H1
FONTS.ui.font.font_id(FONTS.msg.code)            // code block (Monospace)

// UI
FONTS.ui.main_size()                              // 18px
FONTS.ui.dim_size()                               // 15.3px
FONTS.ui.main_font_id()                           // FontId::proportional(18px)

// Header
FONTS.header.font_id()                            // 27px Ithaca

// HintBar
FONTS.hint_bar.key_size()                         // 18px
FONTS.hint_bar.label_size()                       // 18px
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
- `src/theme.rs` — `FontConfig`, `FontSpec`, `FONTS` constant + все layout константы
- `src/main.rs` — загрузка TTF в `egui::FontDefinitions`
- `src/screen_header.rs` — заголовки экранов (uses `FONTS.header.font_id()`)
