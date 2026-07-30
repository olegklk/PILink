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
| [[device_cheatsheet]] | Быстрый доступ: SSH, IP, пути, кнопки, грабли. ~80 строк. Без чтения анберник_сетуп. | `device, quick` |

### Архитектура PI Link

| Page | Description | Tags |
|---|---|---|
| [[pi_link_architecture]] | Модули, режимы, типы, 3-уровневый транспорт Anbernic ↔ relay ↔ PI | `arch` |
| [[pi_rpc_protocol]] | PI RPC: команды, события, PTY, JSONL, streaming | `rpc, protocol` |
| [[rpc_client_implementation]] | PiRpcClient: TCP→PTY, handshake, streaming text_delta, usage | `impl, rpc` |

### UI components

| Page | Description | Tags |
|---|---|---|
| [[ui_components]] | Переиспользуемые компоненты UI: HintBar, CursorList, ScreenHeader, ConnectionDot, PulsingDot, ModelSelector, OskState, ProjectManager | `ui, components` |
| [[ui_dashboard_layout]] | Dashboard layout, layout contract, theme + Press Start 2P font | `ui, dashboard, font` |
| [[markdown_rendering]] | Рендер markdown в SessionView: LayoutJob, HomeVideoBold, per-стиль секции, фиксы обёртки | `ui, markdown, egui` |
| [[model_selector_ui]] | ModelSelector: cursor (→) vs selected (★), wrap-around, centering scroll | `ui, selector` |
| [[project_selector_ui]] | Project Selector + On-Screen Keyboard: OskState, ProjectManager, dashboard ProjectPath секция, relay --cwd | `ui, project, keyboard` |
| [[system_startup]] | **Запуск системы**: dispatcher relay, app на Mac, деплой на Anbernic — полные команды + алиасы (`pi-relay-up`, `pi-deploy`, `pi-relay-kill`) | `startup, runbook, deploy` |
| [[session_view_debug]] | **Диагностика SessionView**: лог-маркеры app + relay, failure modes «Loading session…», быстрая диагностика | `debug, session, loading` |

## Хронология

- [[log]] — append-only лог всех значимых событий (ingest, query, lint, commit)

## Быстрые ответы на частые вопросы

| Вопрос | Читать |
|---|---|
| "Как подключиться к Anbernic по SSH?" | [[device_cheatsheet]] |
| "Что такое PI RPC? Как работает streaming?" | [[pi_rpc_protocol]] |
| "Как запустить систему (dispatcher, app, деплой)?" | [[system_startup]] |
| "Как запустить PI Link на Mac?" | [[system_startup]] (или [[device_cheatsheet#mac-local-test]]) |
| "Почему текст ответа не появляется?" | [[rpc_client_implementation#streaming]] |
| "Почему SessionView показывает 'Loading session…'?" | [[session_view_debug]] |
| "Как переключить модель?" | [[model_selector_ui]] |
| "Как выбрать проект?" | [[project_selector_ui]] |
| "Почему PI не отвечает на команды через pipe?" | [[pi_rpc_protocol#transport]] → PTY required |

## Метрики

- Всего wiki-страниц: **9**
- Raw sources: ~**4** файла
- Средний размер wiki-страницы: **~100 строк** (vs. сырые 800+ строк)
- Оценка экономии токенов: **5–8×** при типичных запросах (по сравнению с чтением монолитов)
- Последнее обновление: **2026-07-30** (новые страницы [[system_startup]] + [[session_view_debug]] + [[markdown_rendering]]; `pi-relay-up`/`pi-deploy` → dispatcher; Markdown рендер переписан на LayoutJob)

---

*Обновляется агентом автоматически при каждом ingest / lint.*
