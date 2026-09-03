---
title: Project Selector
tags: [ui, project, anbernic]
related: [[ui_components]], [[ui_dashboard_layout]], [[model_selector_ui]], [[on_screen_keyboard]], [[project_manager]]
---

# Project Selector

> Обновление 2026-08-03: Авто-обнаружение проектов из сессий PI агента.
> Обновление 2026-07-25: Экран выбора проекта — **первый экран при запуске**.

## Project Selector (первый экран)

Запускается **всегда** при старте приложения. Последний выбранный проект выделен курсором.

### Авто-обнаружение проектов

При первом входе в ProjectSelector приложение запрашивает у dispatcher команду `project_dirs`. Dispatcher сканирует `~/.pi/agent/sessions/`, извлекает `cwd` из первого JSONL каждой сессии и возвращает список уникальных директорий (самые свежие первые).

Логика мерджа (`ProjectManager::merge_discovered_dirs`):
- Обнаруженные директории добавляются в начало списка
- Пути пользователя, которых нет на машине, **сохраняются** (пользователь может удалить их вручную)
- Default project остаётся на позиции 0
- Список обрезается до MAX_RECENT (10)

Пути отображаются с сокращением `$HOME` → `~` (`ProjectManager::display_path`).

### Экран

```
┌─ Select Project ─────────────────────────┐
│ → PIAssistent★   /Projects/PIAssistent   │  ← last/default marked ★
│   stt-comparator  /Projects/stt-c...     │
│   Other Project   /home/user/other/..    │
│ ──────────────────────────────────────   │
│ → + Add project                          │  ← cursor on [+]
└──────────────────────────────────────────┘
```

### Навигация

| Клавиша | Действие |
|---|---|
| ↑ / ↓ | Навигация по проектам + [+] (wrap-around) |
| A | Выбрать проект → Dashboard / [+] → KeyboardInput |
| Y | Открыть контекстное меню управления проектом (Manage) |
| Tab / Select | Открыть Settings (global: theme, host IP) |
| B | Выход из приложения (если дефолтный проект уже установлен). Харнесы НЕ останавливаются — сессии живут на Mac (с 2026-09-03) |

### Контекстное меню (Y → Manage)

Открывается по Y на выбранном проекте (не на [+]). Навигация ↑/↓, выбор A, отмена B.

| Действие | Условие | Описание |
|---|---|---|
| Stop | enabled только если harness running (●) | Останавливает harness по этому пути |
| Open | всегда | Подключается к проекту (connect_by_cwd + select_project) → Dashboard |
| Remove | всегда | Удаляет путь из списка проектов (remove_project) |

### Settings menu (Tab / Select)

Глобальное меню настроек (не привязано к конкретному проекту). Открывается по Tab (Mac) или Select (Anbernic).

| Действие | Условие | Описание |
|---|---|---|
| Theme | disabled (DIM) | Заглушка — будущая настройка темы |
| Host IP: <host:port> | disabled (DIM) | Информационный пункт — показывает адрес dispatcher relay |

> Пункт «Stop harness on exit» удалён (2026-09-03): харнесы никогда не
> останавливаются при выходе. Ручная остановка — Y → Manage → Stop.

Компонент: `Dialog::ProjectManage { project_index, cursor }` — центрированное окно egui::Window с курсорной навигацией.

### Логика

- Если default проект уже установлен → он помечен ★ и стоит первым в списке
- A на проекте → `select_project()` → переход в Dashboard
- A на [+] → переход в Mode::KeyboardInput
- B → `exit(0)` если default уже есть; иначе — no-op (пользователь должен выбрать проект)

## On-Screen Keyboard & ProjectManager →

Экранная клавиатура (OskState, layouts EN/RU, hold-repeat, long-press capital) и управление проектами (персистентность, fast-path reconnect, валидация путей) вынесены в отдельные страницы: [[on_screen_keyboard]] и [[project_manager]].

## Порядок экранов при запуске

```
App::new()
   │
   ├─ Mode::ProjectSelector   ← первый экран (всегда)
   │     │
   │     ├─ A на проекте → Mode::Dashboard (подключение)
   │     └─ A на [+]      → Mode::KeyboardInput
   │                            │
   │                            ├─ X → Menu → Send (path_validate OK) → Mode::Dashboard
   │                            ├─ X → Menu → Send (path_validate FAIL) → draft → Mode::ProjectSelector
   │                            ├─ X → Menu → Clear → очистить текст
   │                            └─ B (сохранить draft)              → Mode::ProjectSelector
   │
   └─ Dashboard (всё как раньше, без секции Project)
```

## Dashboard (упрощён)

```rust
sections = [
    ModelName,       // header (model + tokens)
    LastSession,     // session card (if has_session)
    NewSession,      // [+] button
]
```

Секция `ProjectPath` удалена — проект выбирается на отдельном стартовом экране.
