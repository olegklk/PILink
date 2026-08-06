---
title: Markdown rendering
tags: [ui, markdown, egui, font, bold]
related: [[ui_components]], [[ui_dashboard_layout]]
---

# Markdown rendering в PI Link

## Проблема

PI TUI рендерит markdown с корректным форматированием, а PILink показывал:
- Весь текст **UPPERCASE** — шрифты HomeVideo и PressStart2P стилизованы без регистра
- Нет разницы между **bold** / *italic* — `RichText::strong()` синтезирует bold из regular
- Лишние переносы строк на границах `ui.label()` — каждая inline-смена стиля создаёт новый виджет
- **Текст вылезает за cyan-рамку** при прокрутке — вызвано шириной длинных ToolResult / code blocks, расширяющих ScrollArea

## Диагностические факты

| Файл | Что нашли |
|---|---|
| `src/main.rs` | HomeVideo (primary), PressStart2P (fallback), Ithaca в `font_data` НО НЕ в `families` |
| `Fonts/home-video-font/` | **HomeVideoBold-R90Dv.ttf** (105 KB) — уже есть, но не используется |
| TTF cmap анализ | Все 4 шрифта имеют глыфы U+0430–U+045F, но визуальный стиль = UPPERCASE |

## Решение

### 1. Bold шрифт (real glyphs)
- Регистрация в `main.rs`:
  - `font_data["msg_bold"] = FontData::from_static(HomeVideoBold)`
  - **Отдельное семейство** `FontFamily::Name("msg_bold")` → `["msg_bold"]`
- В `render_markdown` bold-текст рендерится через `theme::MSG.bold` — реальные bold глыфы
- Константа `MSG_FONT_FAMILY_BOLD` = `MSG.bold` (алиас для LayoutJob)

### 2. Wrap fix (LayoutJob)
- Каждый параграф накапливается в `String` + `Vec<LayoutSection>`
- Блок рендерится как **ОДИН** `ui.label(LayoutJob)` — egui делает word-wrap между стиль-сменами
- Fix для "Там\nConnection refused" бага: inline code, bold, italic, soft-break всё внутри одного Job

### 2b. ScrollArea content-width pollution fix
- **Симптом**: после ToolResult с длинной монопстрочкой (traceback) или code block текст в следующих параграфах вылезает за cyan-рамку
- **Причина**: длинный дочерний виджет внутри ScrollArea расширяет внутренний `content_width`. `auto_shrink([false, false])` запоминает это значение в следующий кадр. `ui.available_width()` для LayoutJob возвращает расширенную ширину → параграфы оборачиваются по ней, а не по реальной ширине cyan border
- **Фикс**: захватываем `wrap_width = content_rect.width()` **до** цикла сообщений в `draw_session_view`, устанавливаем `ui.set_width(wrap_width)` перед `for msg` циклом, и **передаём `wrap_width` в `render_message` → `render_markdown` → `md_flush_paragraph`**. LayoutJob всегда использует эту фиксированную ширину, игнорируя pollution от ScrollArea

### 2c. Long-path wrap fix (`break_anywhere`)
- **Симптом**: даже после фикса 2b в конкретной сессии (с TTF font-сканом в ToolResult) сдвиг воспроизводится всегда в одно и том же месте — на строке, которая начинается с `/Users/olegkolokolov/…` (длинный путь без пробелов в monospace шрифте)
- **Причина**: `ui.label(RichText)` и LayoutJob по умолчанию используют `break_anywhere: false` (word-wrap only). Строка без пробелов длиннее `wrap_width` рендерится ЦЕЛИКОМ (как одно длинное «слово») → расширяет ScrollArea `content_width`. markdown в code blocks тоже содержит длинные пути/URL.
- **Фикс**: переключаем `break_anywhere: true` в двух местах:
  - `md_flush_paragraph` — markdown paragraph wrap
  - ToolResult — переписан с `ui.label(RichText)` на LayoutJob с `break_anywhere: true` и ручным `TextFormat` (сохраняет multi-line ToolResult через `\n`)

### 3. Стилевое различие
| Markdown | Фикс | Визуальный дифференциатор |
|---|---|---|
| `**bold**` | `theme::MSG.bold` ("msg_bold") | Реальные bold глыфы (белый) |
| `*italic*` | color (200,215,235) | Светлее shade |
| `` `inline code` `` | `FontFamily::Monospace` + ACCENT | Цветной cyan |
| `# H1..H3` | `ACCENT` + bigger size + bold | Размер + цвет |

## Связанные правки
- `theme.rs`: добавлен `ActiveFont::bold_name()`, `FONT_FAMILY_BOLD`, glyph-константы перешли на `scaled()`
- `app.rs`: переписан `render_markdown` (раньше = per-fragment `ui.label`, теперь = LayoutJob); ToolResult теперь через LayoutJob с `break_anywhere: true`

## Поддержка таблиц (добавлено)
- `ENABLE_TABLES` включён в pulldown_cmark Options
- `Tag::Table/TableHead/TableRow/TableCell` события собираются в `table_rows: Vec<Vec<String>>`
- При `TagEnd::Table` рендерится `egui::Grid` с frame + separator между колонками
- Header row рендерится `.strong()`, data cells — через `render_table_cell()` (перенос, `break_anywhere`)
- `Event::Text`/`Code`/`SoftBreak` внутри `in_table` собираются в текущую ячейку, а не в paragraph
- Ширина колонок: `(wrap_width - margins) / n_cols`, min 60pt

### Грабли egui::Grid для таблиц (важно!)
- **`ui.separator()` внутри Grid** — занимает отдельную ячейку сетки! Сдвигает все последующие ячейки в чужие колонки и взрывает ширину. НЕ использовать; разделение — через `.spacing()`.
- **Grid Id**: egui Grid хранит ширины колонок по Id с предыдущего кадра (однокадровый лаг измерения). Все таблицы с одним Id («md_table») перезаписывают ширины друг друга каждый кадр → пинг-понг, таблица с 3 колонками раскладывается по ширинам от 2-колоночной → уходит за край и расширяет content_width ScrollArea (pollution 2b). Фикс: `ui.id().with(("md_table", msg_idx, table_count))` — `msg_idx` пробрасывается из цикла сообщений, т.к. `ui.id()` одинаков для всех сообщений.
- **`ui.label(RichText)` в ячейке Grid не переносится** (Grid даёт ячейке бесконечную ширину) — все ячейки только через LayoutJob с `max_width` + `break_anywhere`, плюс `.max_col_width(col_w)` в Grid.
- pulldown-cmark 0.12: `TableHead` эмитит `TableCell` БЕЗ `TableRow` — при первом `TableCell` создавать строку, если её нет.
- **Ширина ячейки (fix: таблица на всю ширину)**: ранее было тройное вычитание `cell_w = col_w - 16`, `ui.set_width(cell_w - 10)`, Frame inner_margin = 8 → потеря 18px на колонку, 36px зазор справа при 2 колонках. Фикс: `cell_text_w = col_w - 8` (только inner_margin), `ui.set_width(cell_text_w)` → Frame outer = col_w, таблица занимает всю wrap_width.
