---
title: On-Screen Keyboard & Project Selector
tags: [ui, keyboard, project, input]
related: [[ui_components]], [[ui_dashboard_layout]], [[model_selector_ui]]
---

# On-Screen Keyboard & Project Selector

> Обновление 2026-07-25: Экран выбора проекта — **первый экран при запуске**.
> Экранная клавиатура для ввода путей в отдельном полноэкранном режиме.

## Project Selector (первый экран)

Запускается **всегда** при старте приложения. Последний выбранный проект выделен курсором.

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
| Tab | Переключить stop-on-exit lifecycle |
| B | Выход из приложения (если дефолтный проект уже установлен) |

### Контекстное меню (Y → Manage)

Открывается по Y на выбранном проекте (не на [+]). Навигация ↑/↓, выбор A, отмена B.

| Действие | Условие | Описание |
|---|---|---|
| Stop | enabled только если harness running (●) | Останавливает harness по этому пути |
| Open | всегда | Подключается к проекту (connect_by_cwd + select_project) → Dashboard |
| Remove | всегда | Удаляет путь из списка проектов (remove_project) |

Компонент: `Dialog::ProjectManage { project_index, cursor }` — центрированное окно egui::Window с курсорной навигацией.

### Логика

- Если default проект уже установлен → он помечен ★ и стоит первым в списке
- A на проекте → `select_project()` → переход в Dashboard
- A на [+] → переход в Mode::KeyboardInput
- B → `exit(0)` если default уже есть; иначе — no-op (пользователь должен выбрать проект)

## KeyboardInput (отдельный экран)

Полноэкранное поле ввода + экранная клавиатура:

```
┌─ Add Project ────────────────────────────┐
│ /home/user/new-project/                   │  ← path input field
├──────────────────────────────────────────┤
│  1  2  3  4  5  6  7  8  9  0           │
│  q  w  e  r  t  y  u  i  o  p           │  ← on-screen keyboard
│  a  s  d  f  g  h  j  k  l  /           │
│  z  x  c  v  b  n  m  -  .  _           │
│  ~  spc              ⌫                   │
└──────────────────────────────────────────┘
```

### Навигация

| Клавиша | Действие |
|---|---|
| ↑↓←→ (кратким нажатием) | Двигать курсор по клавиатуре |
| ↑↓←→ (удержание) | Hold-repeat — быстрый перемещение с wrap-around |
| A (быстрое) | Добавить **lowercase** символ |
| A (долгое >0.4s) | Добавить **UPPERCASE** символ, подсветка ячейки жёлтым |
| Y | Backspace |
| X | Подтвердить путь → Dashboard |
| B | Назад в ProjectSelector (или в Dashboard если default уже есть) |

## On-Screen Keyboard (OskState)

```rust
pub struct OskState {
    pub row: usize,
    pub col: usize,
    pub text: String,
    lang: Lang,              // EN / RU
    held: Option<HeldDir>,   // hold-repeat tracker
    a_press_start: Option<f64>, // long-press capital detection
}
```

### Фичи

| Feature | Поведение |
|---|---|
| **Hold-repeat** | Удержание стрелки → повтор с частотой ~14/s (delay 0.35s, period 0.07s) |
| **Long-press A** | >0.4s → capital; <0.4s → lowercase |
| **Lang toggle** | Кнопка `Lng` в layout → EN↔RU |

### Layouts

**EN:**
```
Row 0: 1 2 3 4 5 6 7 8 9 0
Row 1: q w e r t y u i o p
Row 2: a s d f g h j k l /
Row 3: z x c v b n m - . _
Row 4: ~ [space] [DEL] [Lng]
```

**RU:**
```
Row 0: 1 2 3 4 5 6 7 8 9 0
Row 1: й ц у к е н г ш щ з
Row 2: ф ы в а п р о л д /
Row 3: я ч с м и т ь б ю .
Row 4: ~ [space] [DEL] [EN]       ← кнопка показывает текущий язык
```

**EN:**
```
Row 0: 1 2 3 4 5 6 7 8 9 0
Row 1: q w e r t y u i o p
Row 2: a s d f g h j k l /
Row 3: z x c v b n m - . _
Row 4: ~ [space] [DEL] [RU]       ← кнопка показывает текущий язык
```

### Special Keys

| Char | Label | Действие |
|---|---|---|
| `\u{240B}` | DEL | backspace |
| `\u{21BB}` | `EN` / `RU` | переключить язык EN↔RU (показывает **текущую** раскладку) |
| ` ` | spc | пробел |
| `~` | ~ | tilde |

### Hold-repeat

Каждый кадр пока стрелка держится, вызывается `tick_*`. Первый tick → немедленный ход; затем через HOLD_INITIAL_DELAY и каждые HOLD_REPEAT_PERIOD.

### Long-press capital

- `on_a_press(time)` при нажатии A
- `on_a_release(time)` при отпускании
- Если elapsed < LONG_PRESS_THRESHOLD (0.4s) → append lowercase
- Если elapsed >= threshold → append uppercase
- Cursor cell визуально подсвечивается жёлтым при long-press (preview uppercase)

## ProjectManager

Трекит recent projects (max 10) и default project. Персистентность:
`~/.pi-link/config.json`.

```json
{
  "default_project": "/Users/oleg/Projects/PIAssistent",
  "recent_projects": [
    "/Users/oleg/Projects/PIAssistent",
    "/Users/oleg/Projects/stt-comparator"
  ]
}
```

### API

```rust
project_manager.current_project_path()  → Option<&str>
project_manager.current_project_name()  → String  // last path component
project_manager.recent_projects()       → &[String]
project_manager.select_project(path)    → ()       // add + set as default
project_manager.remove_project(path)    → ()
```

### ⚠ Смена проекта = переподключение к релею

Релей `pi_relay.py` — **one-connection-per-PI-process**: `accept()` → одно `init` (с `cwd`) → один PI в этом cwd → `scan_and_send_sessions` один раз → relay до закрытия TCP. Поэтому смена проекта **требует обрыва TCP**, иначе релей живёт со старым PI/старым cwd и `init_sessions` для нового проекта не приходит (баг «No Sessions» после переключения, фикс 2026-07-30).

`PiRpcClient::set_project_path(path)` при смене пути обрывает связь:
`close_session()` + `stream = None` + `state = Disconnected` + `init_sent = false` + `models_handshake_done = false` + `first_poll_at = None` + `history.clear()`. Следующий `poll()` переподключается и шлёт новый `init` → релей форкает новый PI и шлёт свежий `init_sessions`.

Ветка `RpcState::Error` в `poll()` ретраит `try_connect` при `current_session.is_some() || project_path.is_some()` (иначе гонка «релей ещё не вернулся в accept()» → зависание).

## Порядок экранов при запуске

```
App::new()
   │
   ├─ Mode::ProjectSelector   ← первый экран (всегда)
   │     │
   │     ├─ A на проекте → Mode::Dashboard (подключение)
   │     └─ A на [+]      → Mode::KeyboardInput
   │                            │
   │                            ├─ X (подтвердить путь) → Mode::Dashboard
   │                            └─ B                    → Mode::ProjectSelector
   │
   └─ Dashboard (всё как раньше, без секции Project)
```

## Relay Changes

- Удалён `--no-session` из default PI launch command
- Добавлен `--cwd PATH` аргумент в pi_relay.py
- PI стартует в заданной working directory

## Dashboard (упрощён)

```rust
sections = [
    ModelName,       // header (model + tokens)
    LastSession,     // session card (if has_session)
    NewSession,      // [+] button
]
```

Секция `ProjectPath` удалена — проект выбирается на отдельном стартовом экране.
