---
title: On-Screen Keyboard & Project Selector
tags: [ui, keyboard, project, input]
related: [[ui_components]], [[ui_dashboard_layout]], [[model_selector_ui]]
---

# On-Screen Keyboard & Project Selector

> Обновление 2026-08-03: Авто-обнаружение проектов из сессий PI агента.
> Обновление 2026-07-25: Экран выбора проекта — **первый экран при запуске**.
> Экранная клавиатура для ввода путей в отдельном полноэкранном режиме.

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
| Tab / Select | Открыть Settings (global: stop-on-exit toggle, theme, host IP) |
| B | Выход из приложения (если дефолтный проект уже установлен) |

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
| Stop harness on exit | всегда, с чекмарком ✓/☐ | Переключает stop-on-exit lifecycle (persisted). Меню не закрывается чтобы показать новое состояние |
| Theme | disabled (DIM) | Заглушка — будущая настройка темы |
| Host IP: <host:port> | disabled (DIM) | Информационный пункт — показывает адрес dispatcher relay |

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
| X | Открыть контекстное меню (Send / Clear) |
| B | Сохранить draft → назад в ProjectSelector (всегда) |

### Контекстное меню (X → Menu)

Открывается по X в любом режиме (keyboard или edit). Навигация ↑/↓, выбор A, отмена B.

| Действие | Описание |
|---|---|
| Clear | Очистить всё введённое texto (osk_state.clear()) |
| Send | Валидация пути через dispatcher → Dashboard (если OK) или draft + ProjectSelector (если fail) |

Переиспользует `Dialog::InputActions { target: InputMenuTarget::KeyboardPath }` — тот же паттерн что и voice/text input экраны.

### Alert при невалидном пути

Если Send возвращает `path_validate → false` или dispatcher недоступен, на ProjectSelector показывается красный баннер:

```
┌─ ✗ Path does not exist: /bad/path ──────────────┐
│ Path saved as draft — try again with [+]         │
└──────────────────────────────────────────────────┘
```

- Авто-исчезает через 5 секунд (`PATH_ERROR_ALERT_SECS`)
- Очищается при повторном входе в KeyboardInput через [+]
- Путь сохраняется как `path_draft` и восстанавливается при следующем входе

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
project_manager.merge_discovered_dirs(dirs) → ()   // merge PI agent session dirs
project_manager.set_model_for_project(path, provider, model_id) → ()  // save per-project model
project_manager.model_for_project(path) → Option<(String, String)>  // (provider, model_id)
ProjectManager::display_path(path)      → String   // replace $HOME with ~
```

### Per-project model persistence

> Обновлено 2026-08-03.

`ProjectConfig` хранит `project_models: HashMap<String, String>` — маппинг путь проекта → `"provider:model_id"`. Сохраняется в `~/.pi-link/config.json`:

```json
{
  "default_project": "/Users/oleg/Projects/PIAssistent",
  "recent_projects": ["..."],
  "stop_harness_on_exit": true,
  "project_models": {
    "/Users/oleg/Projects/PIAssistent": "anthropic:claude-sonnet-4-20250514"
  }
}
```

При выборе модели в Dashboard/SessionView → `set_model_for_project()`. При подключении к проекту → `model_for_project()` → `pending_model_restore` → `set_model()` после handshake.

### ⚡ Fast-path: повторный выбор того же проекта

> Добавлено 2026-08-07.

Если пользователь вернулся из Dashboard в ProjectSelector и выбрал **тот же** проект, `connect_by_cwd` пропускает переподключение (fast-path). Проверка: `project_path == cwd && state == Connected`. Существующее TCP-соединение с реле и история сессий сохраняются — переход в Dashboard мгновенный.

Если соединение в состоянии Error/Disconnected — срабатывает полный reconnect как раньше.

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
   │                            ├─ X → Menu → Send (path_validate OK) → Mode::Dashboard
   │                            ├─ X → Menu → Send (path_validate FAIL) → draft → Mode::ProjectSelector
   │                            ├─ X → Menu → Clear → очистить текст
   │                            └─ B (сохранить draft)              → Mode::ProjectSelector
   │
   └─ Dashboard (всё как раньше, без секции Project)
```

## Relay Changes

- Удалён `--no-session` из default PI launch command
- Добавлен `--cwd PATH` аргумент в pi_relay.py
- PI стартует в заданной working directory
- Добавлена команда `project_dirs` в pi_dispatcher.py — сканирует `~/.pi/agent/sessions/` и возвращает список рабочих директорий из сессий PI агента

## Path Validation (dispatcher)

Перед подключением к проекту, введённому через OSK, приложение запрашивает у dispatcher проверку существования пути:

```
app → dispatcher:  {"type":"path_validate","path":"/abs/path"}
dispatcher → app:  {"type":"path_valid","path":"/abs/path","exists":true|false}
```

Dispatcher вызывает `os.path.isdir(os.path.expanduser(path))` на хосте. Если путь не существует или dispatcher недоступен — путь сохраняется как `path_draft`, пользователь возвращается на ProjectSelector. Метод: `PiRpcClient::validate_path(path) → Option<bool>`.

## Draft для ввода пути

`App::path_draft: Option<String>` — черновик введённого пути. Сохраняется при:
- B/Esc из KeyboardInput (любой режим — keyboard или edit)
- X с невалидным путём

Восстанавливается при входе в KeyboardInput через [+] на ProjectSelector.

## Dashboard (упрощён)

```rust
sections = [
    ModelName,       // header (model + tokens)
    LastSession,     // session card (if has_session)
    NewSession,      // [+] button
]
```

Секция `ProjectPath` удалена — проект выбирается на отдельном стартовом экране.
