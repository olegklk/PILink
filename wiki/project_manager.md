---
title: ProjectManager
tags: [ui, project, persistence]
related: [[project_selector_ui]], [[pi_rpc_protocol]]
---

# ProjectManager

> Управление проектами: recent projects, default project, per-project model persistence, валидация путей. Персистентность в `~/.pi-link/config.json`.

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
  "project_models": {
    "/Users/oleg/Projects/PIAssistent": "anthropic:claude-sonnet-4-20250514"
  }
}
```

> ⚠ Поле `stop_harness_on_exit` удалено (2026-09-03): харнесы никогда не
> останавливаются при выходе — сессии живут на Mac независимо от клиента.
> Старые config.json с этим полем парсятся без ошибок (поле игнорируется).

При выборе модели в Dashboard/SessionView → `set_model_for_project()`. При подключении к проекту → `model_for_project()` → `pending_model_restore` → `set_model()` после handshake.

### ⚡ Fast-path: повторный выбор того же проекта

> Добавлено 2026-08-07.

Если пользователь вернулся из Dashboard в ProjectSelector и выбрал **тот же** проект, `connect_by_cwd` пропускает переподключение (fast-path). Проверка: `project_path == cwd && state == Connected`. Существующее TCP-соединение с реле и история сессий сохраняются — переход в Dashboard мгновенный.

Если соединение в состоянии Error/Disconnected — срабатывает полный reconnect как раньше.

### 🔄 Смена проекта = detach без abort

> Обновлено 2026-09-03.

При переключении на **другой** проект `connect_by_cwd` вызывает **`detach_session()`**, а не `close_session()`: локальный display-стейт финализируется, но **`{"type":"abort"}` старому харнесу НЕ отправляется** — агент продолжает работать на Mac независимо от клиента (persistent harness + подписка на события в relay переживают дисконнект; при reattach стриминг возобновляется автоматически).

Регресс-тест: `session::tests::detach_session_does_not_abort`.

> ⚠ Историческая справка (legacy `pi_relay.py`, one-PI-per-connection): смена
> проекта требовала обрыва TCP. С TS-dispatcher (persistent harness per cwd)
> это не так — харнес живёт отдельно от клиентского соединения.

### ⚠ Смена проекта = переподключение к релею

Релей `pi_relay.py` — **one-connection-per-PI-process**: `accept()` → одно `init` (с `cwd`) → один PI в этом cwd → `scan_and_send_sessions` один раз → relay до закрытия TCP. Поэтому смена проекта **требует обрыва TCP**, иначе релей живёт со старым PI/старым cwd и `init_sessions` для нового проекта не приходит (баг «No Sessions» после переключения, фикс 2026-07-30).

`PiRpcClient::set_project_path(path)` при смене пути обрывает связь:
`close_session()` + `stream = None` + `state = Disconnected` + `init_sent = false` + `models_handshake_done = false` + `first_poll_at = None` + `history.clear()`. Следующий `poll()` переподключается и шлёт новый `init` → релей форкает новый PI и шлёт свежий `init_sessions`.

Ветка `RpcState::Error` в `poll()` ретраит `try_connect` при `current_session.is_some() || project_path.is_some()` (иначе гонка «релей ещё не вернулся в accept()» → зависание).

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

## Relay Changes

- Удалён `--no-session` из default PI launch command
- Добавлен `--cwd PATH` аргумент в pi_relay.py
- PI стартует в заданной working directory
- Добавлена команда `project_dirs` в pi_dispatcher.py — сканирует `~/.pi/agent/sessions/` и возвращает список рабочих директорий из сессий PI агента

## ⚠ Пустой список сессий для проекта (init_sessions парсит 0)

> Найдено 2026-09-15: VideoStitcher показывал пустой список сессий, хотя релей
> присылал 30 записей. Причина — НЕ в отсутствии сессий: ручной парсер
> `handle_init_sessions` (session.rs) матчил скобки `[ ] { }` по глубине **без учёта
> строковых литералов**. Превью сессии, обрезанное на 200 символах с незакрытой
> скобкой (например `"ffmpeg [in"`), ломало поиск конца массива → 0 записей.
> Проекты с «счастливыми» превью работали. Фикс: string-aware однопроходный
> сканер (пропускает содержимое JSON-строк с учётом `\"`). Регресс-тесты:
> `init_sessions_unbalanced_bracket_in_preview`, `init_sessions_braces_and_quotes_in_preview`.

## Связанные wiki-страницы

- [[project_selector_ui]] — экран выбора проекта (первый экран при запуске)
- [[pi_rpc_protocol]] — RPC протокол, init/handshake, переподключение
- [[ui_components]] — переиспользуемые компоненты UI
