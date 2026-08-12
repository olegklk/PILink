---
title: SessionView Header — Multi-Zone Layout
tags: [ui, session, header, layout]
related: [[ui_components]], [[ui_dashboard_layout]], [[status_images]]
---

# SessionView Header — Multi-Zone Layout

> Обновление 2026-08-06. Шапка SessionView переделана из однострочной в многозонную.

## Структура шапки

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

## Зоны

| Зона | Позиция | Интерактивная | Фокус (Tab) | Действие (A) |
|---|---|---|---|---|
| Model name | Left-top | Да | 0 | Открывает ModelSelector |
| Thinking level | Left-bottom | Да | 1 | Вызывает cycle_thinking_level |
| Status + dot | Right-top | Нет | — | — |
| Tokens/cost | Right-bottom | Нет | — | — |
| Status image | Center (square) | Нет | — | — |

## Адаптивный размер шрифта модели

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

## Стиль зон

- Border: 2px (`SESSION_HEADER_BORDER_W`), цвет ACCENT
- Focused zone: border цвет ACCENT_YELLOW
- Rounding: 6px (`SESSION_HEADER_ROUNDING`)
- Inner padding: 6px (`SESSION_HEADER_PAD`)

## ThinkingLevel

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

### Цвета thinking в UI

| Level | Цвет |
|---|---|
| off | DIM (серый) |
| minimal | rgb(100, 50, 150) (тёмный purple) |
| low | ACCENT_PURPLE |
| medium | ACCENT_GREEN |
| high | ACCENT_YELLOW |
| xhigh | rgb(255, 165, 0) (orange) |
| max | ACCENT_RED |

## Навигация

- **Tab** — циклический переход между интерактивными зонами (model → thinking → model…)
- **A** на zone 0 (model) — открывает ModelSelector
- **A** на zone 1 (thinking) — вызывает `cycle_thinking_level` (следующий доступный уровень)
- **A** без фокуса — открывает TextInput (follow-up)
- **B** — снимает фокус (→ zone 0), повторный B — возврат в Dashboard

## Связанные wiki-страницы

- [[ui_components]] — обзор всех компонентов
- [[status_images]] — DisplayState и status images
- [[model_selector_ui]] — ModelSelector (открывается из zone 0)
