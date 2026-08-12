---
title: ContextMenu & InputActions
tags: [ui, components, menu, input]
related: [[ui_components]], [[project_selector_ui]], [[voice_input]]
---

# ContextMenu & InputActions

> Переиспользуемый stateful widget контекстного меню + меню экранов ввода.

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

### Использование

| Экран | Пункты меню | Триггер |
|---|---|---|
| ProjectSelector (Manage) | Stop / Open / Remove | Y на проекте |
| KeyboardInput (Send/Clear) | Clear / Send | X в любом режиме |
| NewSession / FollowUp (InputActions) | Clear / Send | Tab (Mac) / Y (Anbernic) |

## InputActions — меню экранов ввода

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

## Связанные wiki-страницы

- [[ui_components]] — обзор всех компонентов
- [[project_selector_ui]] — ProjectSelector Manage menu
- [[voice_input]] — VoiceInput экран
