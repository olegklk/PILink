# PI Link — Wiki Index

> Навигационный каталог wiki. Агент читает **этот файл первым** при любом запросе — не читает анберник_сетуп или исходники напрямую.
>
> Структура по [Karparty's pattern](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f): raw sources (immutable) → wiki (LLM-maintained summaries) → schema (AGENTS.md).

---

## Raw Sources (immutable — агент читает, не модифицирует)

| File | Description | Last update |
|---|---|---|
| `../anbernic_setup.md` | **Исходник**: устройство Anbernic, USB CDC-NCM, SSH, SD, Sway, STT. ~860 строк. | 2026-07-23 |
| `../TASKS/*.md` | Спецификации задач (Task 01–06) | 2026-07-23 |
| `../stt-comparator/src/*.rs` | Исходники PI Link (Rust+egui) | 2026-07-23 |
| `../_stage/relay/pi_relay.py` | PTY TCP relay (Python) | 2026-07-23 |

## Wiki Pages (LLM-maintained — агент читает / редактирует)

### Устройство

| Page | Description | Tags |
|---|---|---|
| [[device_cheatsheet]] | Быстрый доступ: SSH, IP, пути, кнопки, грабли. ~170 строк. Без чтения анберник_сетуп. | `device, quick` |
| [[anbernic_deploy]] | Деплой на Anbernic: WiFi/USB scp, hardlinks, структура файлов, cover.png | `device, deploy, anbernic` |
| [[anbernic_troubleshooting]] | Диагностика: «Address already in use», «PI relay unreachable», обновление IP | `device, debug, anbernic, troubleshooting` |

### Архитектура PI Link

| Page | Description | Tags |
|---|---|---|
| [[pi_link_architecture]] | Модули, режимы, типы, 3-уровневый транспорт Anbernic ↔ relay ↔ PI | `arch` |
| [[pi_rpc_protocol]] | PI RPC: команды, события, PTY, JSONL, streaming | `rpc, protocol` |
| [[rpc_client_implementation]] | PiRpcClient: TCP→PTY, handshake, JSON-парсеры, конфиг | `impl, rpc` |
| [[typescript_relay]] | **TypeScript relay (PI SDK)**: замена Python relay, in-process AgentSession, без PTY | `relay, typescript, sdk` |
| [[rpc_streaming_handling]] | Streaming events (text/thinking/toolcall start-delta/end), agent_settled, token usage | `rpc, streaming, impl` |
| [[thinking_levels]] | Thinking level RPC commands: set/get thinking depth | `rpc, thinking, protocol` |
| [[rpc_message_types]] | Типы сообщений RPC: JSON-структуры команд, событий, PTY | `rpc, protocol, messages` |
| [[extension_ui_protocol]] | Extension UI dialog/fire-and-forget protocol + мост relay↔клиент | `rpc, extension, ui-protocol` |
| [[answer_selector_ui]] | **AnswerSelector**: полноэкранные вопросы PI (ask_user_question), рендер как в pi-клиенте | `ui, answer, rpc, extension` |

### UI components

| Page | Description | Tags |
|---|---|---|
| [[ui_components]] | Переиспользуемые компоненты UI: HintBar, CursorList, ScreenHeader, ConnectionDot, PulsingDot, ModelSelector, OskState, ProjectManager | `ui, components` |
| [[ui_dashboard_layout]] | Dashboard layout, layout contract, theme + Press Start 2P font | `ui, dashboard, font` |
| [[markdown_rendering]] | Рендер markdown в SessionView: LayoutJob, HomeVideoBold, per-стиль секции, фиксы обёртки | `ui, markdown, egui` |
| [[model_selector_ui]] | ModelSelector: cursor (→) vs selected (★), wrap-around, centering scroll | `ui, selector` |
| [[project_selector_ui]] | Project Selector: первый экран, авто-обнаружение проектов, навигация, settings | `ui, project` |
| [[on_screen_keyboard]] | Экранная клавиатура: OskState, layouts EN/RU, hold-repeat, long-press capital, KeyboardInput | `ui, keyboard, input` |
| [[project_manager]] | ProjectManager: персистентность, per-project model, fast-path reconnect, path validation, relay --cwd | `ui, project, persistence` |
| [[system_startup]] | **Запуск системы**: навигатор — Mac local test, VSCode debug, manual deploy, aliases, env vars. Детали вынесены в [[dispatcher_relay]] и [[pi_deploy_function]] | `startup, runbook, deploy, vscode, debug` |
| [[dispatcher_relay]] | Dispatcher relay: control plane, флаги, команды, порядок запуска, диагностика | `startup, dispatcher, relay, control-plane` |
| [[pi_deploy_function]] | Функция `pi-deploy`: авто-выбор USB/WiFi, полный код, альтернатива USB-деплоя | `deploy, anbernic, usb, wifi` |
| [[session_view_debug]] | **Диагностика SessionView**: навигатор — поток данных, быстрая диагностика, ссылки на детали | `debug, session, loading` |
| [[session_view_failure_modes]] | 8 failure modes «Loading session…»: причины, логи, решения (BlockingIOError, reconnect, stale response) | `debug, session, failure-modes` |
| [[session_view_log_markers]] | Полные таблицы лог-маркеров SessionView (app side + relay side) | `debug, session, logging` |
| [[context_menu]] | ContextMenu widget + InputActions menus: контекстные меню в UI | `ui, components, menu` |
| [[session_view_header]] | SessionView multi-zone header layout: зоны заголовка сессии | `ui, session, header` |
| [[voice_input]] | VoiceInput: STT timeout, layout, send fix, микрофон | `ui, voice, stt` |
| [[voice_text_postprocessing]] | Постобработка голосового текста: команды, числа, аббревиатуры (порт из Verba) | `stt, text-processing, abbreviations` |

### Проект

| Page | Description | Tags |
|---|---|---|
| [[tasks]] | Обзор задач проекта (TASKS 01–06), статусы, ссылки | `tasks, status` |

## Хронология

- [[log]] — append-only лог всех значимых событий (ingest, query, lint, commit)

## Быстрые ответы на частые вопросы

| Вопрос | Читать |
|---|---|
| "Как подключиться к Anbernic по SSH?" | [[device_cheatsheet]] |
| "Что такое PI RPC? Как работает streaming?" | [[pi_rpc_protocol]] |
| "Как запустить систему (dispatcher, app, деплой)?" | [[system_startup]] → [[dispatcher_relay]] |
| "Что делает dispatcher? Как его запустить/диагностировать?" | [[dispatcher_relay]] |
| "Как работает pi-deploy (авто-выбор USB/WiFi)?" | [[pi_deploy_function]] |
| "Как запустить PI Link на Mac?" | [[system_startup]] (или [[device_cheatsheet#mac-local-test]]) |
| "Как отлаживать в VSCode?" | [[system_startup#2a-отладка-в-vscode-codelldb]] |
| "Почему текст ответа не появляется?" | [[rpc_streaming_handling]] |
| "Почему SessionView показывает 'Loading session…'?" | [[session_view_debug]] |
| "Как переключить модель?" | [[model_selector_ui]] |
| "Как выбрать проект?" | [[project_selector_ui]] |
| "Почему PI не отвечает на команды через pipe?" | [[pi_rpc_protocol#transport]] → PTY required |
| "Как работает контекстное меню?" | [[context_menu]] |
| "Как устроен заголовок SessionView?" | [[session_view_header]] |
| "Как работает голосовой ввод / STT?" | [[voice_input]] |
| "Как работает постобработка текста / аббревиатуры?" | [[voice_text_postprocessing]] |
| "Как переключить уровень мышления (thinking)?" | [[thinking_levels]] |
| "Как работает Extension UI диалог?" | [[extension_ui_protocol]] |
| "Как рендерятся вопросы PI / как ответить?" | [[answer_selector_ui]] |
| "Что такое TypeScript relay? Как запустить?" | [[typescript_relay]] |
| "Какие типы сообщений в RPC?" | [[rpc_message_types]] |
| "Какие задачи в проекте? Каков статус?" | [[tasks]] |

## Sounds & haptics

| Page | Description | Tags |
|------|-------------|------|
| [[sounds]] | Звуки и тактильный фидбек: победа агента — WAV-аккорд + вибромотор Anbernic (evdev FF_RUMBLE, H700 Gamepad) | `ui, feedback` |

## Метрики

- Всего wiki-страниц: **29**
- Raw sources: ~**4** файла
- Средний размер wiki-страницы: **~100 строк** (vs. сырые 800+ строк)
- Оценка экономии токенов: **5–8×** при типичных запросах (по сравнению с чтением монолитов)
- Последнее обновление: **2026-09-15** (pi_deploy_function: launchd-демон com.pilink.daemon владеет портом 9900)

---

*Обновляется агентом автоматически при каждом ingest / lint.*
