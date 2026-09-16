---
title: Wiki Log
tags: [log, meta]
---

# Wiki Log

> Хронология событий wiki: ingest, query, lint, commit.
> Append-only, новые записи — сверху.

## 2026-09-15
- **fix**: пустой список сессий для проекта VideoStitcher. Ручной JSON-парсер `handle_init_sessions` (session.rs) не учитывал строковые литералы при матчинге скобок: превью, обрезанное на 200 символах с незакрытой `[`, ломало поиск конца массива → 0 записей (релей присылал 30). Диагностика: тест харнеса напрямую показал 30 записей в payload, лог на устройстве — «Received 0 session history entries»; симуляция парсера воспроизвела 0. Фикс: string-aware сканер + 2 регресс-теста. Обновлена [[project_manager]].
- **ingest**: обнаружен launchd-демон `com.pilink.daemon` (`~/.pi-link/daemon/pi-link-daemon --port 9900`), управляемый через `~/Library/LaunchAgents/com.pilink.daemon.plist`. Он владеет портом 9900 и перезапускается launchd после kill — bun-релиз из `pi-deploy` (шаг 8) падает с «Failed to listen», но релей работает через демона. Шаг 8 помечен устаревшим в [[pi_deploy_function]]; перезапуск релея — `launchctl kickstart -k gui/$(id -u)/com.pilink.daemon`. Успешный деплой по WiFi (Mac IP 192.168.1.163).

## 2026-09-09
- **feat**: live-форматирование текста во время записи (Вариант D). `VoiceInput` кэширует `tp.process(&engine_text)` и пересчитывает только при изменении содержимого. Пользователь видит отформатированный текст (пунктуация, числа, аббревиатуры) в реальном времени. Обновлена [[voice_input]].
- **fix**: три бага в TextProcessor: (1) «удалить» удаляло предложение — теперь срабатывает только в конце текста (`is_tail_commands_only`); (2) «точка с запятой» не распознавалась из-за пунктуации на токенах — добавлен `strip_punct()`; (3) «дефис/тире» между числами разрывало прогон — проверка перемещена перед `match_command`.
- **fix**: «удалить» удаляло весь текст после `\n`. Два бага: (1) `pop_last_word` использовал `rfind(' ')` вместо `rfind(whitespace)`; (2) `collapse_spaces` вызывал `trim()` который убирал trailing `\n`. Фикс: `rfind(is_whitespace)` + сохранение `\n`; trim только пробелов/табов.

## 2026-09-05
- **fix**: курсор в edit-режиме OSK — позиция курсора не соответствовала символам. Корень: `approx_char_w = font_size_input` (высота ≠ ширина глифа). Фикс: измерение реальной ширины глифа через `ctx.fonts(|f| layout_job)`. Обновлена [[on_screen_keyboard]].

## 2026-09-06 (порт из Verba: постобработка текста + аббревиатуры + hotwords)

- Портированы улучшения механизма распознавания из проекта Verba
  (`~/Projects/SpeechToText`) в stt-comparator (PI Link):
  - `src/text_processor.rs` — rule-based пайплайн: голосовые команды
    (запятая/точка/новая строка/кавычка/с большой буквы/удалить),
    «плюс»/«минус» → символы, числа → цифры (разрядный алгоритм, склейка
    цифр по одной: «три шесть семь» → 367), даты, удаление «ээ/мм»,
    капитализация предложений. Стоимость ≈ 0 даже на Anbernic.
  - `src/abbreviations.rs` + `abbreviations.txt` — словарь аббревиатур
    (~80 записей) с автогенерацией произношений «от противного»
    (ви-пи-эс/вэ-пэ-эс/впс/випиэса…) из написания; matcher — фонетическая
    цепочка целиком (склейка токенов, мягкий знак, дефисы, падежные хвосты).
  - Внешний файл `~/.config/pilink/abbreviations.txt` перекрывает
    встроенный (правка без пересборки).
  - Hotwords (contextual biasing): флаги WS-сервера
    (`--hotwords-file`, `modified_beam_search`) — по умолчанию ВЫКЛ
    (PILINK_HOTWORDS=1 включить; beam search ~2-3x медленнее на слабом CPU).
  - Интеграция: `VoiceInput::stop()` — обработка flush_text перед
    text_buffer; `spawn_server_process()` — hotwords-флаги сервера.
  - Конфигурация env: PILINK_TEXTPROC/NUMBERS/DATES/HESITATIONS/CAPITALIZE/
    ABBREVS/HOTWORDS.
- 32 теста портированных модулей — зелёные. Падающие session/theme тесты —
  предсуществующие (окружение/WIP), не связаны с портом.
- Wiki: [[voice_text_postprocessing]].

## 2026-09-02 — feat | автообнаружение демона: mDNS + reverse UDP

**Проблема:** приложение на Anbernic не видела демон-relay. Демон слушал сеть
(`*:9900`, `0.0.0.0`) корректно — причина была на стороне **адреса**: в
`PI-Link.sh` на устройстве был запечён несуществующий IP (`192.168.1.155`),
а хардкод платформы `platform.rs` (`192.168.1.2`) устарел. Смена роутера/подсети
(`.1.x → .31.x`, Mac теперь `192.168.31.194`) это не чинила, т.к. IP прописывался
только при деплое.

**Решение — два механизма автообнаружения** (app больше не зависит от
захардкоженного IP):

1. **mDNS** (`_pilink._tcp.local.`):
   - демон рекламирует через системный Bonjour `dns-sd` (macOS);
   - приложение резолвит через крейт `mdns-sd` (Rust, чистый, работает на aarch64).
2. **Reverse UDP** (порт 4900): приложение шлёт broadcast `PILINK_DISCOVERY_REQ`,
   демон отвечает `PILINK_DISPATCHER <port>` со своего IP; адрес берётся из source
   reply-пакета. Fallback после mDNS.

Порядок: mDNS → UDP → `PI_RPC_HOST`/default. Фоновый поиск стартует в `new()`
(не блокирует UI), результат кешируется process-wide; `apply_discovery()` в
`connect_by_cwd` применяет найденный host.

**Критичный грабли (packet-capture):** на macOS raw-mDNS-респондер `bonjour-service`
(multicast-dns через SO_REUSEADDR) **НЕ отвечает на QUERY от чужих хостов** —
mDNSResponder владеет портом 5353. Локальный mdns-sd probe на Mac резолвил,
а с устройства — нет (устройство слало `PTR? _pilink._tcp.local.`, ответа 0).
Фикс: на macOS регистрироваться через `/usr/bin/dns-sd -R ...` (системный API).
Путь — именно `/usr/bin/dns-sd`, НЕ `/usr/sbin`. On non-macOS — bonjour-service.

**Проверено с устройства** (`mdns-sd` probe + UDP probe на Anbernic против живого демона):
- mDNS → `192.168.31.194` за **276 ms**
- UDP → `192.168.31.194` за **478 ms**

**Файлы:** `_stage/relay-ts/src/index.ts` (dns-sd advertise + UDP listener 4900);
`stt-comparator/src/discovery.rs` (mdns-sd + UDP, кеш, фон); `session.rs`
(`apply_discovery`, fallback в `dispatcher_rpc`); `Cargo.toml` (+`mdns-sd`, `if-addrs`).

**Деплой:** демон пересобран (`install_daemon.sh install`), слушает TCP `*:9900`,
UDP `*:4900`, dns-sd активен. Rust app пересобран под aarch64 и задеплоен
(пинг в `PI-Link.sh` = `192.168.31.194` как fallback). Тест-примеры (`examples/`)
удалены.

**Wiki:** [[typescript_relay]] — секция «Автообнаружение демона»; [[system_startup]],
[[device_cheatsheet]] — приоритет discovery над `PI_RPC_HOST`.

## 2026-08-13 — fix | sounds.rs: self-heal unmute + диагностика «нет звука, вибро работает»

**Инцидент:** на Anbernic сработала только вибрация, звук победы не играл.

**Диагноз (проверено на устройстве):** PipeWire-синк `Built-in Audio
Internal Speaker` был в состоянии **MUTED** (`wpctl status` →
`[vol: 0.75 MUTED]`). ALSA при этом в норме (`amixer -c 0`: Speaker [on],
Line Out 97%). Mute жил только в сессии Wireplumber — нигде не персистился
(нет `/var/lib/wireplumber` state, нет в `es_settings.cfg`), т.е. источник
транзиентный (горячая клавиша / quick menu).

**Фикс на устройстве:** `wpctl set-mute @DEFAULT_AUDIO_SINK@ 0` —
звук заработал (поток `output_FL/FR → CDC PCM Codec-0` активен,
`aplay` exit 0).

**Fix в коде (`sounds.rs`):** перед проигрыванием на Anbernic модуль
вызывает `wpctl set-mute @DEFAULT_AUDIO_SINK@ 0` через один `sh -c`
(fire-and-forget, ошибки в `/dev/null`). Сохранена логика aplay (`-q`)
→ paplay-фолбэк.

**Деплой:** `cargo zigbuild --release --target aarch64-unknown-linux-gnu`
✅, scp→/tmp + atomic mv (прямой scp на запущенный ELF падает:
`dest open: Failure`). Старый бинарь: `pi-link.aarch64.bak`.

**Wiki:** sounds.md — секция «Диагностика» + self-heal блок.


## 2026-08-11 — Wiki granularity: split 3 more monolith pages into 5 atomic files

**Разбиты:**
- `system_startup.md` (329→193): выделены `pi_deploy_function.md`, `dispatcher_relay.md`
- `session_view_debug.md` (226→76): выделены `session_view_failure_modes.md`, `session_view_log_markers.md`
- `rpc_client_implementation.md` (182→117): выделен `rpc_streaming_handling.md`

**Итого за день:** 13 → 27 wiki-страниц, средний размер ~100 строк.

## 2026-08-12 — TypeScript Relay: исправлены init_sessions (per-cwd) + обновлены алиасы

**Исправлено:** `sendInitSessions()` сканировал ВСЕ поддиректории → одинаковые сессии для всех проектов. Теперь фильтрует по `this.cwd` через `sanitizeCwd()`.

**Обновлены алиасы в `~/.zshrc`:**
- `pi-relay-up` → `cd _stage/relay-ts && bun run src/index.ts --port 9900` (было: `python3 pi_dispatcher.py`)
- `pi-relay-kill` — без изменений (универсальный)

**Статус модели:** TypeScript relay возвращает `get_state` с моделью корректно, но Rust app показывает `Current model: (none)`. Проблема: Rust app получает `thinkingLevel` из response, но не обновляет `current_model`. Требуется дальнейшая диагностика.

## 2026-08-11 — TypeScript Relay (PI SDK) — прототип

**Создан**: `_stage/relay-ts/` — TypeScript замена `pi_relay.py` + `pi_dispatcher.py`.
**Технология**: PI SDK (`createAgentSession()` from `@earendil-works/pi-coding-agent`).
**Ключевое отличие**: in-process AgentSession вместо subprocess+PTY. Нет PTY, нет BlockingIOError, нет process management.
**Статус**: Прототип работает. Dispatcher + per-project harnesses. Протестировано: ping, path_validate, project_dirs, harness_request/stop/list, init, get_state.
**Следующий шаг**: Интеграция с Rust app (PiRpcClient) для проверки полного flow.
**Wiki**: создана страница [[typescript_relay]].

## 2026-08-11 — Wiki granularity: split 4 monolith pages into 10 atomic files

**Принцип**: много мелких файлов (~80–150 строк) > несколько больших энциклопедий. Каждый инкапсулированный блок = отдельный файл.

**Разбиты:**
- `ui_components.md` (357→117): выделены `context_menu.md`, `session_view_header.md`, `voice_input.md`
- `pi_rpc_protocol.md` (470→292): выделены `thinking_levels.md`, `extension_ui_protocol.md`
- `device_cheatsheet.md` (302→168): выделены `anbernic_deploy.md`, `anbernic_troubleshooting.md`
- `project_selector_ui.md` (323→111): выделены `on_screen_keyboard.md`, `project_manager.md`

**Результат:** 22 wiki-страницы (было 13), средний размер ~100 строк. Все ссылки `[[]]` проставлены, `index.md` обновлён.

**Добавлено в AGENTS.md:** секция "Wiki Granularity Principle" — требование хранить знания дискретно.

## 2026-08-11 — VSCode CodeLLDB debug: launch.json + tasks.json

**Проблема**: `.vscode/launch.json` лежал в `stt-comparator/src/.vscode/` (не там, где видит VSCode), содержал шаблон `"program": "${workspaceFolder}/<program>"` без реального пути, не было `tasks.json`.
**Решение**: Перенесён в `stt-comparator/.vscode/`, переписан с `cargo`-блоками для всех 3 бинарей (`pi-link`, `md_dump`, `repro_shift`) + Debug и Test конфигурации. Создан `tasks.json` с build/run/test/check/clean задачами. Добавлен раздел 2a в [[system_startup]].

## 2026-08-09 — Fix: VoiceInput — таймаут + layout + Send + session loading

**Проблема 1**: STT модель грузится ~40с, но через 5с таймаута UI переключался на текстовый ввод (бесполезен без клавиатуры).
**Решение 1**: `voice_is_usable()` не применяет таймаут на Anbernic. Константа `STT_LOADING_TIMEOUT_SECS` удалена.

**Проблема 2**: В NewSession voice mode VoiceInput рисовался без ScreenHeader — статус-строка и текст перекрывались.
**Решение 2**: Добавлен `ScreenHeader::new("✎ Voice Input")` перед VoiceInput + исправлен расчёт высоты текстовой области в `VoiceInput::draw()`.

**Проблема 3**: После Send в меню InputActions диалог не закрывался — меню оставалось поверх SessionView.
**Решение 3**: Добавлено `self.dialog = Dialog::None` в Send handler для NewSession и FollowUp.

**Проблема 4**: "Loading session…" навсегда в некоторых сессиях. Выход и повторный вход не помогали.
**Решение 4**: Убрана проверка `!self.loading_history` из `load_session_messages()`. Этот флаг — UI индикатор, не должен блокировать отправку запросов. При reconnect запрос теперь отправляется повторно.

**Файлы**: `app.rs`, `theme.rs`, `voice_input.rs`, `session.rs`, `wiki/ui_components.md`, `wiki/session_view_debug.md`.

## 2026-08-07 — Fix: ES сервис называется `essway`, не `emulationstation`

**Проблема**: `systemctl restart emulationstation` → `Unit emulationstation.service not found`
**Решение**: правильный сервис — `essway.service` (EmulationStation-with-Sway). Обновлены все wiki-страницы и `pi-deploy`.

Также выяснено: ES показывает `cover.png` (из `gameinfo.xml`), а не `screenshot.png`. Добавлено `cp screenshot.png → cover.png` в deploy-скрипт.

## 2026-08-07 — Improve: pi-deploy авто-детект USB/WiFi транспорта

**Изменение**: `pi-deploy` превращён из алиаса в shell-функцию с авто-определением транспорта.
- `ping -c 1 -W 1 192.168.44.2` → USB (CDC-NCM через `en13`), быстрее и стабильнее
- Fallback → WiFi (`192.168.1.209`)
- Также обновлён порт-конфиг (README, port.json, gameinfo.xml, gamelist.xml, screenshot.png)
- Также применён hardlinks fix (2 файла вместо 6)

Обновлены wiki: `system_startup.md`, `device_cheatsheet.md`

## 2026-08-07 — Lint: деплой — все 6 "копий" PI-Link.sh это hardlinks на 2 файла

**Открытие**: inode analysis показал что все 6 локаций PI-Link.sh — это не отдельные файлы, а hardlinks на 2 реальных:
- `/roms` → симлинк на `/storage/roms`
- inode 851985: `/storage/roms/ports/PI-Link.sh` (корневой, запускается ES) + 2 hardlink-а
- inode 75453: `/storage/roms/ports/pilink/PI-Link.sh` (подпапка) + 2 hardlink-а

**Действие**: обновлены wiki-страницы `device_cheatsheet` и `system_startup` — деплой упрощён с цикла по 6 локаций на обновление 2 реальных файлов. Алиас `pi-deploy` тоже обновлён.

## 2026-08-08 — Fix: Esc не работает на экранах TextInput / NewSession (после ввода текста)

**Проблема**: На Mac в режимах TextInput и NewSession Esc переставал работать
**после ввода хотя бы одного символа**. Tab (меню) работал, Clear из меню
восстанавливал Esc. До ввода текста Esc работал нормально.

**Корень бага**: `handle_dialog_keys()` использовал `std::mem::replace(&mut self.dialog, Dialog::None)`
безусловно — диалог `ExitSaveDraft` закрывался на **первом же кадре**,
даже если пользователь не нажал ни Yes ни No. Диалог мелькал один кадр
и исчезал без действия. Esc при этом не закрывал экран.

Flow бага:
1. Пользователь вводит текст → `text_input_buffer` не пустой
2. Esc → `back = true` → `self.dialog = ExitSaveDraft` (т.к. текст не пустой)
3. Кадр N+1: `handle_dialog_keys` → `mem::replace` закрывает диалог → `yes=false, no=false` → ничего
4. Диалог мелькает один кадр и исчезает. Экран остаётся открытым.

До ввода текста Esc работал потому что выход был прямой (без диалога):
`current_text` пустой → `mode = Dashboard` сразу.

**Фикс**: Диалог `ExitSaveDraft` удалён полностью. Теперь Esc на экранах
ввода всегда авто-сохраняет draft (если текст не пустой) и выходит сразу —
без подтверждения. Тот же паттерн, что уже работал в TextInput.
Также добавлен guard `if !yes && !no { return; }` в `handle_dialog_keys()`
для защиты от аналогичного бага с `ClearConfirm`.

**Изменения**:
- Удалён `Dialog::ExitSaveDraft` (enum variant + handler + renderer)
- Удалён `DIALOG_WIDTH_DRAFT` (unused)
- `Mode::NewSession` back handler: авто-сохранение draft + выход
- `handle_dialog_keys`: guard перед `mem::replace`

## 2026-08-07 — Fix: +New Session создавал follow-up в старой сессии вместо новой
- **Проблема**: при выборе +New Session в Dashboard и вводе промпта, промпт отправлялся как follow-up в последнюю сессию, а не в новую.
- **Причина 1**: `start_session()` отправлял только `prompt` (type: "prompt"), но по RPC протоколу PI для создания новой сессии нужна сначала команда `new_session`. Без неё `prompt` интерпретируется как новый turn в текущей сессии.
- **Фикс 1**:
  - `session.rs`: добавлено поле `pending_new_session_prompt: Option<String>`.
  - `session.rs`: `start_session()` теперь отправляет `new_session` и сохраняет промпт в pending.
  - `session.rs`: в `handle_response` добавлен обработчик `new_session` — при успешном ответе отправляет сохранённый `prompt`.
- **Причина 2**: после создания новой сессии список сессий в Dashboard не обновлялся — `init_sessions` отправляется relay только при подключении.
- **Фикс 2**:
  - `pi_relay.py`: добавлена relay-local команда `refresh_sessions` — relay перехватывает её и отправляет свежий `init_sessions`. `pi_cwd` передаётся в `_bridge_loop`.
  - `session.rs`: добавлен метод `refresh_session_history()` — отправляет `refresh_sessions` relay.
  - `session.rs`: `handle_agent_settled()` вызывает `refresh_session_history()` после каждого завершения работы агента.
- **Файлы:** src/session.rs, src/app.rs, _stage/relay/pi_relay.py, wiki/pi_rpc_protocol.md

## 2026-08-07 — Fix: SessionView default header focus = none (не model name)
- **Проблема**: при входе в SessionView по умолчанию фокус стоял на ячейке model name в header (жёлтая рамка), хотя пользователь хочет нейтральное состояние.
- **Фикс**: 
  - `theme.rs`: добавлена константа `SESSION_HEADER_FOCUS_NONE: usize = 2`.
  - `app.rs`: начальное `session_header_focus` = `SESSION_HEADER_FOCUS_NONE` (было `0` = model).
  - `app.rs`: новый хелпер `enter_session_view()`, сбрасывающий фокус в «none» и выставляющий `Mode::SessionView`. Все переходы в SessionView (из Dashboard, ModelSelector, SessionsView, TextInput и др.) заменены на хелпер — каждое посещение сессии начинается без подсветки.
  - `app.rs`: B/Back в SessionView теперь сбрасывает фокус в «none» (было в `0` = model), а уже из «none» B → Dashboard.
- **Файлы:** src/app.rs, src/theme.rs

## 2026-08-07 — Fix: повторный выбор проекта больше не зависает
- **Проблема**: при возврате из Dashboard в ProjectSelector и повторном выборе того же проекта приложение зависало на несколько секунд.
- **Причина**: `connect_by_cwd` без проверки рвал рабочую TCP-связь с реле (`stream = None`), запускал `dispatcher_harness_request` (блокирующий TCP) и `TcpStream::connect_timeout` (5s timeout) на UI-потоке. Реле успевало обнаружить разрыв, обработать stale-подключение от `port_listening` (dispatcher) и заново сканировать сессии — всё это блокировало UI.
- **Фикс**: добавлен fast-path в `connect_by_cwd` — если `project_path` совпадает и `state == Connected`, переподключение пропускается. Существующая связь + история сессий используются без изменений.
>
> Формат: `## [YYYY-MM-DD] event | subject`

---


## [2026-08-07] fix(ui): Таблицы markdown занимают всю ширину экрана

**Баг**: таблицы в теле сообщений не растягивались на всю ширину — справа
оставался большой зазор (~36px при 2 колонках).

**Причина**: тройное вычитание ширины ячейки:
```
cell_w = col_w - 16          // ← вычитание 1 (непонятно откуда)
ui.set_width(cell_w - 10)    // ← вычитание 2
Frame inner_margin = 4*2 = 8 // ← добавляет padding к outer
```
Итого: Frame outer = col_w - 16 - 10 + 8 = col_w - 18. Потеря 18px на колонку.

**Фикс**: одна переменная `cell_text_w = col_w - 8` (только inner_margin),
`ui.set_width(cell_text_w)` → Frame outer = col_w, таблица занимает wrap_width.

---

## [2026-08-07] fix(ui): DisplayState — историческая сессия → Done, cancel → Cancelled

**Баги:**
1. После загрузки исторической сессии статус показывал "Responding" вместо "Done".
   Причина: `from_last_message()` видел Assistant как последнее сообщение и возвращал
   `AssistantText`. Но историческая сессия по определению завершена.
   **Фикс**: убрал `from_last_message()`, при загрузке истории ставим `Done` напрямую.
2. Cancel показывал "Done" вместо отдельного статуса.
   **Фикс**: добавлен `DisplayState::Cancelled` → `debug_small.png`, `cancel()` ставит его.

---

## [2026-08-07] feat(ui): DisplayState — streaming-aware статусные картинки

**Изменения:**
1. `status_images.rs`: `DisplayState` расширен streaming-вариантами:
   - Thinking (thinking_start), AssistantText (text_start)
   - ToolRead (toolcall name="read"), ToolBash ("bash"), ToolOther (остальные)
   - WaitingInput, Done, LoadingHistory
2. `session.rs`: `PiRpcClient` хранит `display_state: DisplayState`, обновляется
   в handle_message_update, handle_agent_end, start_session, send_prompt, cancel
3. После `get_messages` — `DisplayState::from_last_message()` выводит состояние
   из последнего сообщения загруженной сессии
4. `app.rs`: использует `DisplayState::resolve(rpc.display_state(), loading_history)`
5. Правило «последовательных вызовов»: подряд идущие вызовы одного инструмента
   не меняют картинку — смена только при появлении другого типа блока/tool call

**Принцип**: статусная картинка отражает real-time активность агента
(thinking/reading/bash/tools/responding), а не только грубый SessionStatus.

---

## [2026-08-07] refactor(ui): Status images — DisplayState (системные состояния)

**Изменения:**
1. `status_images.rs`: добавлен `DisplayState` enum — более широкий чем `SessionStatus`
2. Системные состояния (loading_history) имеют приоритет над состоянием агента
3. `LoadingHistory` → `assistant_small.png` (рыбка читает список сообщений)
4. `for_display_state()` вместо `for_status()` — принимает `DisplayState`
5. `app.rs`: `DisplayState::resolve(session_status, is_loading_history())` — единая точка резолва
6. Статус-текст тоже учитывает DisplayState: "Loading…" при подгрузке истории

**Принцип**: статусная картинка отражает не только состояние агента, но и состояние системы в целом.

---

## [2026-08-07] refactor(ui): Dashboard — последние 5 сессий + All Sessions + New Session

**Изменения:**
1. `dashboard.rs`: переписан с sub_cursor на cursor-based навигацию
2. Убран DashboardSection::NewSession — "+New Session" теперь часть Sessions section
3. Структура списка:
   - Последние 5 сессий (новые сверху)
   - "All Sessions (NN)" — если сессий больше 5
   - "+New Session" — внизу списка
4. Указатель → (стрелка) вместо brackets [ ]
5. Отступ на размер указателя — строки не прыгают при перемещении
6. Длинные названия обрезаются с "..."
7. Вторая строка (cost + date):
   - Выделенная строка: ACCENT_YELLOW
   - Невыделенная: DIM
8. `app.rs`: обновлена навигация для нового API Dashboard

**Файлы:** dashboard.rs, app.rs

---


## [2026-08-07] refactor(ui): SessionsView — по аналогии с ProjectSelector

**Изменения:**
1. `sessions_view.rs`: переписан с использованием CursorList на простой usize cursor
2. Указатель в виде стрелки → (как в ProjectSelector) вместо brackets [ ]
3. Показывает максимум 5 последних сессий (новые сверху)
4. Если больше 5 — пункт "All Sessions (NN)"
5. Следующий элемент — "+New Session" вместо "[+]"
6. Убраны brackets, используется стрелка → для фокуса
7. Добавлен enum SessionAction (Open/NewSession/AllSessions)

**Файлы:** sessions_view.rs, app.rs

---


## [2026-08-07] fix(ui): Mac text input — без pgUp/pgDown + Clear остаётся в текстовом режиме

**Изменения:**
1. `hint_bar.rs`: добавлена `hint_text_mac()` — только Menu + Back, без pgUp/pgDown (на Mac клавиши Q/Z перехватываются TextEdit как символы)
2. `app.rs`: оба call site (NewSession, TextInput) используют `hint_text_mac()` вместо `hint_text()` в текстовом режиме
3. `app.rs`: Clear в контекстном меню (InputActions):
   - **Anbernic**: переключает на голосовой ввод (kill_server + VoiceInput::new())
   - **Mac**: просто очищает буфер, остаётся в текстовом режиме
4. `app.rs`: `voice_is_usable()` и `voice_is_usable_text_input()` теперь возвращают `false` на Mac (STT никогда не доступен)

**Файлы:** hint_bar.rs, app.rs

---


## [2026-08-07] fix(ui): VoiceInput без рамки + text_input шрифт через theme + скролл

**Изменения:**
1. `theme.rs`: добавлен `UiFonts::text_input` (scale = 1.5, т.е. 18 × 1.5 = 27px) с методами `text_input_size()` и `text_input_font_id()`. Вынесен в theme.rs вместо захардкоженного `main_size() * 2.0`.
2. `voice_input.rs`: убрана рамка `frame_panel()` вокруг текстовой области — текст на чёрном фоне без border
3. `app.rs` `draw_text_edit_fill`: убрана рамка `frame_panel()`, шрифт через `FONTS.ui.text_input_size()`, TextEdit обёрнут в `ScrollArea::vertical()` — длинный текст скроллится вертикально, HintBar остаётся закреплённым у нижнего края

**Файлы:** theme.rs, voice_input.rs, app.rs

---


## [2026-08-07] fix(ui): Скроллбар у края экрана + ProjectSelector без рамки

**Изменения:**
1. Скроллбар на всех экранах сдвинут к правому краю экрана (4px вместо 12px):
   - Добавлен `SCROLLBAR_MARGIN = 4.0` в theme.rs
   - CursorList (ModelSelector, SessionsView): ScrollArea rect расширен на `PANEL_MARGIN_H - SCROLLBAR_MARGIN`
   - SessionView: scroll_rect расширен до `border_rect.max.x - SCROLLBAR_MARGIN`
   - ProjectSelector: ScrollArea rect расширен аналогично
2. ProjectSelector: убрана рамка (border + grey fill + inner_margin), список теперь на чёрном фоне

**Файлы:** theme.rs, cursor_list.rs, app.rs

---


## [2026-08-07] refactor(ui): Единый HintBar — централизованный компонент

**Проблема:** HintBar рисовался по-разному на каждом экране:
- Dashboard — через `TopBottomPanel::bottom` (другой panel, другие отступы)
- SessionView — кастомный rect + ручная рисовка разделительной линии
- SessionsView — резервировал место, но вообще не рисовал HintBar
- Остальные — inline flow, но без разделительной линии

**Решение:**
1. `HintBar::show_inner` теперь сам рисует 2px ACCENT-линию-разделитель над bar
2. Все 8 экранов используют единый паттерн: `add_space(remaining)` → `HintBar::show_from_slice`
3. Dashboard переделан с TopBottomPanel на inline CentralPanel
4. SessionView упрощен — убран кастомный rect, используется стандартный паттерн
5. SessionsView починен — добавлен отсутствующий HintBar

**Файлы:** hint_bar.rs, app.rs, dashboard.rs, sessions_view.rs

---


## [2026-08-06] feat(ui): Двухстрочное отображение модели (provider + name)

**Изменения:**
1. Название модели разбито на два блока:
   - Provider (например "openrouter") — серым цветом (DIM), 1 строка
   - Model name — белым цветом, до 2 строк
2. Уменьшены шрифты:
   - Provider: `dim_size() - 1.0` (~14px)
   - Model: `main_size() - 2.0` (~16px)
3. Оба блока центрированы вертикально в ячейке

**Пример:**
```
┌──────────────┐
│  openrouter  │  ← DIM, 14px
│   qwen-2.5-  │  ← WHITE, 16px
│    72b-...   │  ← WHITE, 16px (2 строки)
└──────────────┘
```

**Файлы:** `app.rs` (draw_session_view)

---


## [2026-08-06] fix(rpc): Модель меняется только со второй попытки

**Проблема:** При выборе модели в ModelSelector, модель менялась только со второй попытки.

**Причина:** Race condition между `set_model` и `get_state`:
1. Пользователь выбирает модель → `set_model()` обновляет `current_model` локально
2. `set_model()` также отправляет `get_state` для обновления contextWindow
3. PI отвечает на `get_state` ДО обработки `set_model`
4. `get_state` response handler перезаписывает `current_model` СТАРОЙ моделью
5. UI показывает старую модель

**Решение:**
1. Добавлен обработчик `set_model` response — обновляет модель из `data` (full Model object)
2. `get_state` handler теперь обновляет модель ТОЛЬКО если `id == "init-state"` (handshake)
3. `model-refresh` (после set_model) больше не перезаписывает модель

**Файлы:** `session.rs` (handle_response)

---


## [2026-08-06] feat(ui): Адаптивный размер шрифта модели + разделитель над HintBar

**Изменения:**
1. Название модели теперь адаптивное: базовый размер 18px, если не помещается → 16px → 14px
2. Вместо рамки вокруг HintBar — горизонтальная линия 2px (ACCENT) над ним
3. Линия отделяет контент от hint bar визуально

**Логика адаптивности:**
```rust
let base_size = FONTS.ui.main_size(); // 18px
// Если текст не помещается в 2 строки при базовом размере:
if (too wide) → try base_size - 2.0 (16px)
if (still too wide) → try base_size - 4.0 (14px)
```

**Разделитель:**
```rust
let line_y = hint_rect.min.y - 2.0;
ui.painter().hline(
    hint_rect.min.x..=hint_rect.max.x,
    line_y,
    egui::Stroke::new(2.0, ACCENT),
);
```

**Файлы:** `app.rs` (draw_session_view)

---


## [2026-08-06] feat(ui): SessionView header — квадратная картинка, рамка вокруг hint bar

**Изменения:**
1. Центральная ячейка с картинкой теперь квадратная (140×140), ширина = высоте
2. Рамка вокруг messages area закомментирована
3. Вместо этого добавлена рамка вокруг hint bar (2px, ACCENT, rounding 8px)

**Файлы:** `app.rs` (draw_session_view)

---


## [2026-08-06] feat(rpc): cycle_thinking_level + полный справочник RPC

**Проблема:** Ранее thinking level переключался через контекстное меню с выбором из списка.
Это требовало помнить какие варианты доступны для конкретной модели.

**Решение:** Переключились на `cycle_thinking_level` — одна команда PI сам cycling через
доступные уровни и возвращает новое значение в ответе. ThinkingLevel enum расширен до 7
вариантов (off/minimal/low/medium/high/xhigh/max) с парсером из RPC строки.

**Обновление уровня:** из двух источников:
1. `get_state` response → `data.thinkingLevel` (при handshake и смене модели)
2. `cycle_thinking_level` response → `data.level` (после цикла)

**Wiki:** `pi_rpc_protocol.md` переписан как полный справочник — все 30+ команд,
все события, Extension UI протокол, типы сообщений.

**Файлы:** `session.rs` (ThinkingLevel, cycle_thinking_level, parse get_state),
`app.rs` (убран context menu → простой cycle вызов)

---


## [2026-08-06] feat(ui): SessionView multi-zone header with status images

**Проблема:** Шапка SessionView была однострочной (model + status + tokens в одну линию), неинформативной.

**Решение:** Переделана в многозонную 140px шапку с тремя колонками:
- Left-top: model name (char wrap) — интерактивная, Tab→A открывает ModelSelector
- Left-bottom: thinking level indicator — интерактивная, Tab→A открывает ContextMenu (No/Low/Med/High)
- Center: 125x125 статусная картинка (PNG из `Images/small_93x124/`)
- Right-top: status label + connection dot
- Right-bottom: tokens/cost

**Файлы:** `app.rs` (draw_session_view), `session.rs` (ThinkingLevel), `status_images.rs` (новый модуль), `theme.rs` (константы)

**Теги:** `ui, header, session-view, thinking-level, status-images`

---


## [2026-08-06] feat(ui): Settings menu — global settings dialog (Tab/Select)

**Проблема:** `stop_harness_on_exit` — глобальная настройка (применяется ко всем harness всех проектов), но была в контекстном меню конкретного проекта (семантически неверно).

**Решение:** Создан отдельный `Dialog::Settings` который открывается по Tab (Mac) / Select (Anbernic). Содержит:
- ✓ Stop harness on exit — toggle с чекмарком, меню не закрывается при переключении
- ☐ Theme — disabled (заглушка)
- Host IP: <host:port> — disabled, информационный пункт (показывает `dispatcher_endpoint()`)

Убран `exit:stop`/`exit:keep` trailing text из ScreenHeader (теперь в Settings).
Убран `stop_harness_on_exit` из контекстного меню проекта (Y → Manage).

**Файлы:** `session.rs` (добавлен `dispatcher_endpoint()`), `hint_bar.rs` (добавлен Settings в `hint_project()`), `app.rs` (`Dialog::Settings`, Tab → open, render, toggle logic).

## [2026-08-06] feat(ui): stop_harness_on_exit toggle moved from HintBar to context menu

**Изменение:** Tab-тоггл `stop_harness_on_exit` убран из HintBar (и из `hint_project()`) и перенесён в контекстное меню ProjectSelector (Y → Manage). Пункт «Stop harness on exit» показывает чекмарк ✓/☐ текущего состояния. Меню не закрывается после переключения, чтобы пользователь видел обновлённый чекмарк.

**Файлы:** `context_menu.rs` (добавлен `checked` field + `with_checked()` + рендер ✓/☐), `hint_bar.rs` (убран ExitTgl из `hint_project()`), `app.rs` (убран Tab-тоггл, добавлен пункт меню idx=3 с `keep_menu_open`).

## [2026-08-05] feat(font): Font system v2 — per-context scales вместо FontSizeRole

**Проблема:** старая система (`FontSizeRole` × `FontFamilyDef`) была слишком сложной — 11 ролей, 4 семейства, FONT_* константы разбросаны по коду. При смене шрифта нужно было подбирать base_size и надеяться что все derived sizes корректны. Нет раздельного контроля для session history vs UI vs headers vs HintBar.

**Решение:** `FontConfig` (`theme::FONTS`) с 4 независимыми группами:

1. **MsgFonts** — regular/bold/italic файлы + per-type scales:
   - user, assistant, tool, system, thinking, table, code
   - heading_h1, heading_h2, heading_h3
2. **UiFonts** — один шрифт, два масштаба: main (18px) и dim (15.3px)
3. **HeaderFonts** — один шрифт, один масштаб (27px)
4. **HintBarFonts** — отдельный шрифт, key/label scales

**Удалено:** `FontSizeRole` enum, `FontFamilyDef` struct, `UI`/`HEADING`/`MSG`/`MSG_HEADING` constants, все `FONT_*` constants (FONT_BODY, FONT_SMALL, FONT_HINT, ...), все `*_font_id()` helper functions.

**Файлы:** theme.rs (новый FontConfig), main.rs (упрощённая регистрация), app.rs, hint_bar.rs, screen_header.rs, sessions_view.rs, context_menu.rs, dashboard.rs, model_selector.rs, voice_input.rs

---

## [2026-08-04] fix(session): pending_prompt — defer send when switch_session in flight

**Баг:** При отправке нового промпта в завершённую историческую сессию:
1. Текст на секунду появлялся как user message
2. Затем исчезал и заменялся старыми сообщениями из конца сессии

**Причина (race condition):**
- View mode → `switch_session()` + `send_message_smart()` в одном фрейме
- `switch_session` ставит `status=Working` (плейсхолдер «Loading session…»)
- `send_message_smart` видит Working → отправляет `follow_up` вместо `prompt`
- `get_messages` response перезаписывает `session.messages` старыми данными
- `follow_up` попадает в пустую очередь idle-агента → никогда не обрабатывается

**Фикс:** `send_message_smart` проверяет `loading_history` и откладывает промпт в `pending_prompt`. `handle_get_messages_response` отправляет его через `send_prompt()` после загрузки.

**Коммит:** `3fa602d`

---

## [2026-08-03] feat(ui): switch_session для точных данных + формат как в PI

**Проблема 1: огромные числа (миллионы токенов)**
- Каждое assistant-сообщение содержит `usage.input` = размер контекста для этого ответа
- Суммирование даёт 17M — технически правильно (PI тоже суммирует), но неинформативно
- Решение: показывать **cost в $** (SUM of `usage.cost.total`) — разумные числа ($0.08–$1.87)

**Проблема 2: header не меняется при переключении сессий**
- `get_session_stats` возвращает данные только активной сессии PI
- При просмотре исторической сессии PI не переключается → данные не меняются
- Решение: `switch_session(sessionPath)` — PI загружает сессию, `get_session_stats` возвращает точные данные

**Проблема 3: формат display_short**
- PI показывает `178k/1M (16.9%) $3.15`
- Обновлён `display_short()` на такой же формат

**Архитектура:**
- Список сессий (SessionsView): relay scan при подключении → `$X.XX` (быстро, без PI)
- Открытие сессии: `switch_session` → PI загружает → `get_messages` + `get_session_stats` → точные данные
- Парсер `handle_get_messages_response` обрабатывает оба формата:
  - Relay: `{role, content}`
  - PI: `{type: "message", message: {role, content}}`

**Файлы:** `src/session.rs` (switch_session, display_short, handle_get_messages_response), `src/app.rs`, `src/sessions_view.rs`, `src/dashboard.rs`, `_stage/relay/pi_relay.py`

---

## [2026-08-03] feat(ui): SessionView header = Dashboard header + per-project model persistence

**Изменения в SessionView header:**
1. Вместо session title (preview) теперь показывается **имя текущей модели** (как в Dashboard)
2. Справа: **PulsingDot + статус сессии** (Working/Waiting Input с пульсацией, Done — статичный) + **токены** + **connection dot**
3. Tab в SessionView открывает ModelSelector (возврат в SessionView, не Dashboard)
4. HintBar обновлён: добавлена кнопка `[Tab] Model`

**Per-project model persistence:**
1. `ProjectConfig` хранит `project_models: HashMap<String, String>` — маппинг путь → `"provider:model_id"`
2. При выборе модели в Dashboard/SessionView → `set_model_for_project()` → сохраняется в `~/.pi-link/config.json`
3. При подключении к проекту → `schedule_model_restore()` → `pending_model_restore` → `set_model()` после handshake
4. `remove_project()` также удаляет сохранённую модель для этого пути

**Файлы**: `src/project_manager.rs` (project_models, json_str_map, set_model_for_project, model_for_project), `src/app.rs` (pending_model_restore, model_selector_from_session, schedule_model_restore, draw_session_view header, Tab handler), `src/hint_bar.rs` (hint_session_text + Model button)

---

## [2026-08-03] feat(keyboard): контекстное меню Send/Clear вместо прямого X confirm

**Изменения в поведении KeyboardInput:**

1. **X** теперь открывает контекстное меню (вместо прямого подтверждения пути)
2. Меню содержит: **Send** (валидация + connect) и **Clear** (очистка текста)
3. Паттерн аналогичен voice/text input: `Dialog::InputActions { target: InputMenuTarget::KeyboardPath }`
4. Работает в обоих режимах (keyboard и edit)
5. HintBar обновлён: `[X] Add` → `[X] Menu`

**Файлы**: `src/app.rs` (InputMenuTarget::KeyboardPath, handle_keys, draw_dialog), `src/hint_bar.rs` (hint_keyboard, hint_keyboard_edit, hint_keyboard_normal)

---

## [2026-08-03] feat(keyboard): валидация пути + B/Esc всегда в ProjectSelector

**Изменения в поведении KeyboardInput:**

1. **B/Esc** (оба режима — keyboard и edit): всегда сохраняет draft и возвращает в ProjectSelector (раньше: edit mode → toggle в keyboard mode; keyboard mode → Dashboard если default есть)
2. **X (confirm)**: только если текст не пустой + валидация пути через dispatcher:
   - `path_validate` → dispatcher проверяет `os.path.isdir` на хосте
   - `Some(true)` → connect_by_cwd + Dashboard
   - `Some(false)` / `None` → draft + ProjectSelector
3. **Новая команда dispatcher**: `path_validate` / `path_valid`
4. **Новый метод PiRpcClient**: `validate_path(path) → Option<bool>`

**Файлы**: `_stage/relay/pi_dispatcher.py`, `src/session.rs` (validate_path), `src/app.rs` (KeyboardInput handlers)

---


## [2026-08-02] fix(relay): BlockingIOError при отправке больших session_messages
- **Симптом**: при открытии сессии в SessionView сообщения не загружаются («Loading session…» навсегда). Касается только проектов с большими сессиями (>300KB). Маленькие сессии и другие проекты работают нормально.
- **Диагностика**: relay в `_bridge_loop()` работает с non-blocking сокетом. `sock.sendall()` для ответов >128KB (macOS TCP send buffer) бросает `BlockingIOError`. Исключение не ловится внутренним `except (JSONDecodeError, UnicodeDecodeError)`, попадает во внешний `except Exception` и убивает bridge loop. Клиент получает обрезанный ответ или дисконнект.
- **Фикс**: `sock.setblocking(True)` перед `sendall()`, `sock.setblocking(False)` в `finally` — по аналогии с фиксом для `init_sessions` (failure mode 0).
- **Обновлённые файлы**: `_stage/relay/pi_relay.py`, `wiki/session_view_debug.md`

---

## [2026-08-01] fix(rpc): повторный ввод не обрабатывался — follow_up vs prompt
- **Симптом**: пользователь отправляет сообщение из SessionView (повторный вход), оно рендерится локально, но PI его не обрабатывает. Теги: «при повторном входе мои новые сообщения не обрабатываются».
- **Диагностика**: лог pilink показал `response: follow_up (id: req-2) success:true` — команда уходила, но `follow_up` по семантике PI ставится в очередь и доставляется **после текущего turn**. Если агент уже `agent_settled` (Done), текущего turn нет → сообщение висит в `queue_update` вечно.
- **Корень**: `send_message_smart` при `Done`/`WaitingUserInput` вызывал `send_message` (`type:"follow_up"`). Старый комментарий «PI treats follow_up as a new turn since the agent is settled» был ошибочен.
- **Фикс**: новый метод `PiRpcClient::send_prompt(content)` — отправляет `type:"prompt"` (новый turn) в **существующую** сессию (добавляет user-сообщение + assistant-плейсхолдер, не заменяя локальный Session как `start_session`). `send_message_smart` теперь при idle зовёт `send_prompt`, при `Working` — `send_message` (follow_up в очередь, что корректно).
- **Файлы**: src/session.rs (`send_prompt`, `send_message_smart`)
- **Воспроизведение**: `python3` скрипт на прямом TCP к harness подтверждал — `follow_up` после settled → `queue_update` без обработки; `prompt` после settled → новый turn + `agent_settled`.

## [2026-08-01] feat | input screens: меню InputActions + чёрное текстовое поле на Mac
- **Проблема**: на Mac при наборе текста нажатие Y (и Backspace) срабатывало как глобальная команда Clear и удаляло весь текст; поле ввода было белым и занимало только верх фрейма
- **Решение 1 — меню**: прямые X (Send) и Y (Clear) на экранах NewSession/TextInput заменены контекстным меню `Dialog::InputActions` (пункты Clear / Send). Открытие: `Tab` на Mac, `Y` на Anbernic. Использован переиспользуемый `context_menu::ContextMenu`
- **Решение 2 — цвет/заполнение**: `draw_text_edit_fill()` ставит `TEXT_INPUT_BG` (чёрный) через `ui.visuals_mut()` (egui 0.29 без `background_color`), текст белый, `desired_rows` считается из `available_height` → поле заполняет весь фрейм
- **HintBar**: `hint_voice()` / `hint_text()` обновлены (убраны `[X] Send` / `[Y] Clear`, добавлен `[Menu]`)
- **Файлы**: src/app.rs (Dialog::InputActions, InputMenuTarget, handle_keys, draw_dialog, draw_text_edit_fill), src/hint_bar.rs (key_menu, hint_voice, hint_text), src/theme.rs (TEXT_INPUT_BG)

## [2026-07-30] feat | project selector: контекстное меню Manage (Y)
- **Проблема**: HintBar переполнен, Y сразу выполняет Stop — нет места для новых действий
- **Решение**: Y открывает контекстное меню `Dialog::ProjectManage` с тремя действиями:
  - **Stop** — останавливает harness (enabled только если running ●)
  - **Open** — подключается к проекту → Dashboard (дублер A)
  - **Remove** — удаляет путь из списка проектов
- **HintBar**: `[Y] Stop` → `[Y] Manage`
- **Реализация**: курсорное меню в egui::Window, навигация ↑/↓, выбор A, отмена B
- **Файлы**: src/app.rs (Dialog::ProjectManage, handle_dialog_keys, draw_dialog), src/hint_bar.rs (hint_project)


## [2026-07-30] feat | markdown rendering: LayoutJob + HomeVideoBold
- **Проблема**: UPPERCASE текст, нет различия bold/italic, лишние переносы
- **Фикс 1**: HomeVideoBold шрифт зарегистрирован в main.rs в отдельном семействе `FontFamily::Name("home_video_bold")`
- **Фикс 2**: render_markdown переписан на egui LayoutJob — параграф = 1 label, word wrap корректный
- **Фикс 3**: bold → реальные bold глыфы через FontFamily::Name("home_video_bold"), inline code → Monospace+ACCENT, italic → lighter shade (200,215,235)
- **Важно**: HomeVideoBold НЕ добавлен в Proportional/Monospace — иначе egui брал бы первый подходящий (regular) и жирный синтезировался бы вместо реального bold
- **Runtime panic fix**: `FontFamily::Name("home_video_bold") is not bound` — добавлен в отдельное кастомное family, не в Proportional
- **Файлы**: src/main.rs, src/theme.rs (bold_name, FONT_FAMILY_BOLD, glyph scaling), src/app.rs (render_markdown)
- **Результат**: 50/51 тестов; runtime panic исправлен; приложение стартует и рендерит Markdown с различением стилей

## [2026-07-30] fix | ScrollArea content-width pollution: текст вылезает за cyan border при прокрутке
- **Симптом**: при прокрутке сессии текст на строчках после длинного ToolResult/code block вылезает за cyan-рамку
- **Причина**: дочерние виджеты без wrap (long monospace lines) расширяют ScrollArea `content_width`; `auto_shrink(false)` запоминает его, `ui.available_width()` возвращает расширенную ширину LayoutJob'у
- **Фикс**: `wrap_width = content_rect.width()` захватывается ДО цикла сообщений; передаётся в `render_message` → `render_markdown` → `md_flush_paragraph`; `LayoutJob::wrap.max_width` использует `wrap_width`, а не `ui.available_width()`
- **Файлы**: `src/app.rs` (draw_session_view, render_message, render_markdown, md_flush_paragraph)

## [2026-07-30] fix | ROOT CAUSE left-shift: oversized galley + Region::expand_to_include_rect
- **Симптом**: после строки с длинным путём `/Users/...` ВСЕ последующие строки сдвинуты влево (за cyan border)
- **Репродукция**: `src/bin/repro_shift.rs` — лог координат показал `[user] rect = [[-7.7..]`, `[para3] = [[-7.7..]` — сдвиг max_rect.min.x с 18 на -7.7
- **Механизм** (egui 0.29):
  1. plain `ui.label(RichText)` → word-wrap `break_anywhere: false` → длинное «слово» (путь) = galley 629px > max_rect 604px
  2. egui right-align'ит oversized виджет: rect = [-7.7 … 621.7] — левый край ЗА border
  3. `Region::expand_to_include_rect` (`egui/src/layout.rs:57`) делает `max_rect = max_rect.union(rect)` → max_rect.min.x = -7.7 **навсегда**
  4. cursor.min.x для следующих top_down виджетов = max_rect.min.x → сдвиг всех последующих сообщений
- **Фикс**: ВСЕ текстовые пути (md paragraphs, ToolResult, User, System, code blocks) → LayoutJob с `break_anywhere: true` + явный max_width = wrap_width. Galley никогда не шире border → union не срабатывает
- **Урок**: в egui max_rect — это SOFT max («try not to expand, but will if have to»); нельзя полагаться на него как на жёсткий clip
- **Коммит**: 3cce83a

## [2026-07-30] fix | long-path shift: ToolResult paths stretch ScrollArea
- **Симптом**: в конкретной сессии (с TTF font-сканом в ToolResult) сдвиг текста воспроизводится всегда на строке с `/Users/olegkolokolov/...`
- **Причина**: `ui.label(RichText)` и LayoutJob по умолчанию `break_anywhere: false`; строка длиннее wrap_width без пробелов рендерится целиком → расширяет content_width
- **Фикс**: `break_anywhere: true` в `md_flush_paragraph`; ToolResult переписан с `ui.label(RichText)` на LayoutJob с `break_anywhere: true` + ручным `TextFormat`
- **Файлы**: `src/app.rs` (render_message ToolResult, md_flush_paragraph)

## [2026-07-30] fix | relay: sendall(\"init_sessions\") на non-blocking сокете → BlockingIOError

**Симптом:** иногда при подключении к проекту сессия показывает "Loading session…" и никогда не загружается.

**Причина:** в persistent mode relay делал `conn.setblocking(False)` ДО `_flush_leftover_and_scan()`. Внутри `scan_and_send_sessions()` вызывается `sock.sendall(init_sessions_msg)`. На non-blocking сокете, если send buffer заполнен (клиент не успевает читать), `sendall()` бросает `BlockingIOError`. Ошибка ловилась общим `except Exception` outer loop и проглатывалась — клиент никогда не получал `init_sessions`.

**Фикс:** `conn.setblocking(True)` перед `_flush_leftover_and_scan()`, `conn.setblocking(False)` после. Тот же фикс в `relay_with_pty()` (default mode). Добавлен явный лог `BlockingIOError` в `scan_and_send_sessions()`.

**Бонус:** relay `read_session_messages()` теперь обрабатывает `content` как массив content blocks (а не только строку), как это делает app-side `extract_message_text()`.

---

## [2026-07-30] fix | «Loading session…» зависает, если соединение оборвалось после отправки команды

**Симптом (после предыдущего фикса):** иногда сессия открывается и показывает сообщения, иногда — вечное «Loading session…».

**Причина:** предыдущий фикс добавил `pending_session_load` и перепосылку после реконнекта, но перепосылка стояла за гвардом `if !self.loading_history`. Сценарий зависания: 1) выбрали сессию при `Connected` → команда отправлена, `loading_history = true`; 2) TCP-связь упала **до ответа** (relay/PI вышел, read/write error) → `state`/`stream` сброшены, но `loading_history` остался `true`; 3) `poll()` переподключился, но гвард `!loading_history` ложный → перепосылка **пропущена**; 4) `pending_session_load` остаётся, ответ никогда не придёт (новая связь = новый relay/PI без состояния) → вечный плейсхолдер.

**Фикс (`session.rs`):**
1. На **каждом** обрыве связи (`Ok(0)`, read error, write error) сбрасываем `loading_history = false` — in-flight `session_messages` теряется вместе с TCP-связью, пусть реконнект перепошлёт.
2. В обеих ветках реконнекта `poll()` перепосылка стала **безусловной** при `pending_session_load.is_some()` (убран гвард `!loading_history`): свежая связь не может иметь in-flight ответ, `send_session_messages_request` сам выставит `loading_history = true`.

**Тесты:** 35 passed ✅

---

## [2026-07-30] fix | Сессия из списка открывается, но сообщения не грузятся («Loading session…» + «✓ Connected to PI daemon»)

**Симптом:** Выбор сессии в SessionsView → SessionView показывает «Loading session…», затем ниже «✓ Connected to PI daemon» и больше ничего. Сообщения не появляются. Бывает не всегда («иногда»).

**Причина:** `load_session_messages` шлёт команду `session_messages` через `send_raw`, а `send_raw` **молча дропает команду, если `self.stream == None`** (соединение разорвано). `loading_history = true` всё равно ставится, ответ никогда не приходит. Затем `poll()` переподключается (Disconnected→Connected) и пушит баннер «✓ Connected to PI daemon» в список сообщений исторической сессии — мусор для просмотра истории, а реальные сообщения не грузятся, т.к. команда потеряна. «Иногда» — потому что состояние соединения в момент выбора плавает (релей ещё не вернулся в `accept()` после смены проекта, или transient read/write error разорвал связь).

**Фикс (`session.rs`):**
1. Новое поле `pending_session_load: Option<String>`.
2. `load_session_messages` всегда сохраняет путь в `pending_session_load` и создаёт плейсхолдер; если уже `Connected && !loading_history` — шлёт команду сразу (`send_session_messages_request`), иначе `poll()` дошлёт после реконнекта.
3. В обеих ветках реконнекта `poll()` (Disconnected и Error): после handshake, если `pending_session_load` есть и `!loading_history` — повторная отправка `session_messages`. Баннер «✓ Connected to PI daemon» пушится только при `pending_session_load.is_none()` (живая сессия, не историческая загрузка).
4. `handle_get_messages_response`: `loading_history` и `pending_session_load` чистятся безусловно (даже при малформированном ответе — иначе бесконечный ретрай на каждом реконнекте).
5. `close_session`, `start_session` сбрасывают `pending_session_load`/`loading_history`.

**Тесты:** 35 passed ✅

---

## [2026-07-30] fix | Пустой список сессий («No Sessions») после переключения проекта

**Симптом:** Выход из Dashboard → ProjectSelector → выбор *другого* проекта открывает Dashboard, где список сессий всегда пустой (No Sessions) и больше не заполняется.

**Причина:** Релей `pi_relay.py` — **one-connection-per-PI-process**: `accept()` → читает ОДНО `init` (с `cwd`) → форкает ОДИН PI в этом cwd → `scan_and_send_sessions` (один раз) → relay до закрытия TCP. Смена проекта = нужна новая TCP-связь, чтобы релей убил старый PI, вернулся в `accept()`, а новый `init` (новый cwd) → новый PI + новый `init_sessions`.

Но `PiRpcClient::set_project_path()` лишь ставил `init_sent = false` и звал `history.clear()`, **оставляя `state == Connected` и stream открытым**. В `poll()` ветки `Disconnected`/`Error` (единственные, где зовётся `send_init_message()` + handshake) не срабатывали → релей жил со старым PI/старым cwd, новый `init_sessions` не приходил → `history` пуст.

**Фикс (`session.rs`):**
1. `set_project_path` при смене пути: `close_session()` + `stream = None` + `state = Disconnected` + `init_sent = false` + `models_handshake_done = false` + `first_poll_at = None` + `history.clear()`. Следующий `poll()` переподключается → новый `init` → релей форкает новый PI и шлёт `init_sessions`.
2. Ветка `RpcState::Error` в `poll()` теперь ретраит `try_connect` не только при живой сессии, но и при `project_path.is_some()` — иначе гонка (релей ещё не вернулся в `accept()`) → connect refused → `Error` → зависание (т.к. `current_session = None`).

**Тесты:** 35 passed ✅

---

## [2026-07-29] fix | Dashboard: spacing между блоками + информативные превью сессий

**Что исправлено:**
1. **Spacing**: Добавлен отступ 2px между блоками сессий в списке (`ui.add_space(SESSION_ROW_SPACING)`) — ранее блоки перекрывались
2. **Превью**: В списке сессий теперь показывается первые 60 символов первого user message вместо короткого ID

**Как это работает:**
- Relay читает до 20 строк из каждого .jsonl файла
- Ищет `type=message` с `role=user` → извлекает `content` (string или массив text blocks)
- Использует первые 60 символов как `preview`
- Если нет `sessionName` — использует preview как имя сессии (до 40 символов)

**Тесты:** 34 passed ✅
**Коммит:** `3eaa837`

---

## [2026-07-29] feat | SessionView: отображение содержимого сессий с markdown-рендерингом

**Что сделано:**
1. **RPC: загрузка истории сообщений**
   - `load_session()` теперь после `switch_session` отправляет `get_messages` запрос
   - `handle_get_messages_response()` парсит массив сообщений с поддержкой:
     * string content (user messages): `Hello!`
     * array content (assistant/toolResult): `[{"type":"text","text":"..."}, {"type":"toolCall",...}]`
   - `MessageRole::ToolResult` для сообщений от инструментов
   - `extract_message_text()` — извлекает текст из разных форматов content
   - `walk_json_array_bodies()` — для ручного парсинга массивов JSON без serde

2. **json_str_field() bug fix**
   - Исправлен баг: `json_str_field(json, "text")` находил `"text"` в `"type":"text"` (значение вместо ключа)
   - Теперь ищет `"key":` паттерны, пропуская значения, где имя ключа — просто значение другого поля

3. **SessionView: стилизация по ролям + markdown**
   - `render_message()` — рендеринг одного сообщения с учётом роли:
     * **User** — cyan, префикс `> `
     * **Assistant** — белый, markdown (заголовки, параграфы, списки, links)
     * **ToolResult** — gray (MUTED), усечённый до 300 chars
     * **System** — gray italic
   - `render_markdown()` — pulldown-cmark рендеринг:
     * Заголовки (`#`, `##`, `###`) — крупнее и accent
     * Параграфы с отступами
     * Code blocks (` ``` `) — в тёмной рамке, monospace, с подсветкой языка
     * Inline код (`` ` ``) — accent color, monospace
     * Bold/italic текст
     * Списки (• для первого уровня, – для вложенных)
     * Горизонтальные разделители

4. **pulldown-cmark** добавлен как dependency (lightweight markdown parser)

**Тесты:** 34 passed (+5 новых: 5 для extract_message_text)
**Коммит:** `d7cacef`

---

## [2026-07-29] feat | Dashboard: список всех сессий + новый стиль (чёрный фон, пунктирная рамка)

**Что сделано:**
1. **Relay (`pi_relay.py`):** `scan_and_send_sessions()` — сканирует `~/.pi/agent/sessions/<escaped-path>/`, читает первые lines .jsonl файлов, отправляет `init_sessions` JSON клиенту перед relay loop
2. **session.rs:** `SessionEntry` struct (id, name, timestamp, file), `history: Vec<SessionEntry>`, `handle_init_sessions()` парсер, `load_session(id)` — send `switch_session` RPC
3. **dashboard.rs:** полностью переписан — session list с курсором вместо одной карточки:
   - **Фон:** чёрный (убран цвет статуса)
   - **Не в фокусе:** пунктирная белая рамка + белый шрифт
   - **В фокусе:** сплошная жёлтая рамка + cyan шрифт
   - `draw_dashed_rect()` — ручная отрисовка пунктирных рамок с закруглёнными углами
   - Навигация ↑↓ по списку сессий внутри секции
4. **app.rs:** `focus_up/down` с поддержкой навигации внутри session list, A → `load_session()`
5. **theme.rs:** `SESSION_ROW_HEIGHT`, `SESSION_ROW_SPACING`, `SESSION_ROW_ROUNDING`, `SESSION_ROW_BORDER_DASH` и др.

**Тесты:** relay path encoding ✅, session scan ✅ (16 entries for PIAssistent), cargo test: 28 passed

---

## [2026-07-29] fix | Relay: leftover от init сообщения терялся → handshake не доходил до PI

**Проблема:** Init message и handshake команды (`get_available_models`, `get_state`) приходили в одном TCP-сегменте. Relay читал init и молча отбрасывал оставшиеся 71+ байт (`leftover = ... pass`). PI запускался, но не получал handshake-команды → models не появлялись → таймаут → "Relay Unreachable".

**Фикс:** `read_init_message()` теперь возвращает `leftover` байты. После форка PI — они записываются в PTY master (PI stdin) с retry-циклом (EAGAIN, 0.1s wait, макс. 6с).

**Тесты:** `read_init_message` — ✅ (71 байт leftover корректно извлечены)

---

## [2026-07-29] fix | Relay: `~` (tilde) в пути проекта — os.chdir() не расширяет

**Проблема:** Если путь проекта сохранён как `~/Projects/ESP32`, `os.chdir('~/Projects/ESP32')` падает с `No such file or directory` — Python не интерпретирует `~` (это shell-подстановка).

**Фикс:**
- **Relay (`pi_relay.py`)**: `os.chdir(os.path.expanduser(pi_cwd))` — раскрывает `~` в `$HOME`
- **Rust (`session.rs`)**: `expand_tilde()` — раскрывает `~/` в `$HOME/` перед формированием init-сообщения, чтобы relay всегда получал абсолютный путь (корректный лог)

---

## [2026-07-29] feat | PI agent запускается в выбранной директории + продолжение сессии (-c)

**Проблема:** PI relay запускал `pi --mode rpc` в фиксированной директории (`--cwd` relay), а не в той, что выбрал пользователь на Project Selector. Также PI не продолжал последнюю сессию (`-c` отсутствовал).

**Решение:** Добавлен init-протокол между PI-Link и relay:

1. **Relay (`pi_relay.py`)**: после TCP-коннекта читает JSON init-сообщение от клиента ({"type":"init","cwd":"/path"}), извлекает `cwd` и `pi_cmd`, использует их при запуске PI. Таймаут 3 сек, дефолт `pi --mode rpc -c`.
2. **PiRpcClient (`session.rs`)**: при подключении к relay отправляет init-сообщение с текущим project path. Добавлено поле `project_path: Option<String>` и метод `set_project_path()`.
3. **App (`app.rs`)**: при выборе проекта в ProjectSelector или KeyboardInput вызывает `rpc.set_project_path(Some(path))`. При старте приложения восстанавливает project path из ProjectManager.

**Тесты:** 28 passed

**Wiki:** обновлён `pi_rpc_protocol.md` — добавлен раздел «Init phase»

---

## [2026-01-10] fix | Keyboard rows now use full width (asymmetric gap fix)

**Проблема**: После исправления overflow оставалась асимметрия — справа от клавиатуры gap был значительно больше, чем слева.

**Причина**: `ui.horizontal()` в egui не растягивается автоматически на всю доступную ширину. Строки клавиатуры получали минимально необходимую ширину, оставляя видимый gap справа.

**Решение**: Обернуть каждую `ui.horizontal()` строку в `ui.allocate_ui(egui::vec2(available_width, ...))`, принудительно задавая ширину равной `ui.available_width()`.

```rust
for (row_idx, row_chars) in layout.iter().enumerate() {
    ui.allocate_ui(egui::vec2(available_width, cell_h + spacing), |ui| {
        ui.horizontal(|ui| {
            // ... cells
        });
    });
}
```

**Все 28 тестов проходят**

---

## [2026-07-25] fix | Keyboard input screen right-edge clipping

**Исправлены layout проблемы на экране ввода пути:**

### 1. Input field overflow
- Удалён вызов `ui.set_min_width(field_w)` внутри Frame
- Проблема: `field_w = ui.available_width()` включал только внешний margin, но Frame имеет свой inner_margin
- Результат: содержимое выходило за границы Frame, обрезая правый край
- Решение: использовать естественную ширину из `allocate_ui()`

### 2. Keyboard grid cell_w calculation
- Обновлён расчёт ширины ячеек с учётом spacing
- Формула: `cell_w = (available_width - total_spacing) / cols`
- Ранее не учитывались gaps между ячейками (spacing=2.0, 5 gaps = 10px)
- Результат: общая ширина ряда превышала available_width, обрезая правые ячейки

**Все 28 тестов проходят**

---

## [2026-07-26] feat | Platform-aware hints, CLEAR клавиша, path draft, B=ProjectSelector

**Исправлены замечания пользователя:**

### 1. Text wrapping в input field
Исправлен расчёт `chars_per_line`: для Press Start 2P font glyph width ≈ font_size (не 0.65×).
```rust
let approx_char_w = font_size_input; // fixed-width pixel font
let inner_w = field_w - PROJECT_INPUT_PADDING * 2.0;
let chars_per_line = (inner_w / approx_char_w).max(1.0) as usize;
```

### 2. Platform-aware HintBar
Добавлены `key_select()`, `key_back()`, `key_clear()`, `key_submit()`, `key_edit()` в hint_bar.rs. Все hints теперь используют эти функции: enter/esc на Mac, A/B/Y/X на Anbernic.

### 3. Draft для path input
- Добавлено поле `path_draft: Option<String>` в App
- При B из KeyboardInput без X — текст сохраняется в draft
- При входе в KeyboardInput (A на [+]) — draft восстанавливается

### 4. CLEAR клавиша
- Добавлена в оба layout'ы (row 4, col 4): `['~', ' ', NEWLINE, BACKSPACE, CLEAR, LANG_TOGGLE]`
- Отображается как "CLR" на сетке
- `activate_char(CLEAR)` → `text.clear(); cursor_pos=0; scroll_line=0;`

### 5. B на Dashboard → ProjectSelector
- Dashboard B handler: вместо `exit(0)` → переход в `Mode::ProjectSelector`
- При смене проекта (другой путь выбран) → `rpc.close_session()` для restart PI в новом пути

**Тесты:** 28 passed (+1 новый `test_vertical_col_6_skips_special_row`, обновлён `test_vertical_col_5_skips_special_row` для новой ширины row 4=6).

---

## [2026-07-25] fix | Dynamic field height, vertical wrap fix for row 4, EN/RU toggle label

**Исправления по замечаниям:**

### 1. Динамическая высота поля ввода
Вместо фиксированной высоты 5 строк высота растёт по мере ввода (от 1 до MAX_VISIBLE_LINES=5).
```rust
let visible_vlines = cmp::min(total_vlines, MAX_VISIBLE_LINES).max(1);
let field_h = visible_vlines as f32 * line_h;
```

### 2. Вертикальный wrap с пропуском row 4
`move_up`/`move_down` теперь ищут первую строку в направлении wrap, где `desired_col < row.len()`:
- Row 4 имеет 5 клавиш (`, spc, NL, DEL, EN/RU)` → cols 0-4
- Для col ≥ 5: row 4 «прозрачен» — cursor перескакивает через него
- Пример: row 3 col=5 `n` → ↓ → row 0 col=5 `6` (minует row 4)

### 3. LANG_TOGGLE показывает имя языка
`self.osk_state.lang().label()` = "EN" / "RU" (пользователь сделал это локально).

**Тесты:** 27 passed (+1 новый: `test_vertical_col_5_skips_special_row`).

---

## [2026-07-25] feat | OSK: input edit mode, font ×3, cursor, vertical wrap fix, Lng cursor fix, 5-line field

**5 изменений (замечания пользователя):**

### 1. Vertical wrap с сохранением колонок (`desired_col`)
Добавлено поле `desired_col` — при движении ↑/↓ по клавиатуре колонка сохраняется. При возврате к длинному ряду колонка восстанавливается, при движении в короткий ряд — clamp к его последней ячейке.

### 2. Cursor на Lng кнопке остаётся при смене языка
Убран `self.row = 0; self.col = 0;` в `activate_char(LANG_TOGGLE)`.

### 3. Input field ограничен 5 линиями с upward scroll
- `MAX_VISIBLE_LINES = 5`
- Фиксированная высота поля ввода = 5 × (line_height)
- `scroll_line` — первая видимая visual line (автоматический scroll вверх при переполнении)

### 4. Режим редактирования (Tab → toggle)
- Новая команда **Tab** (Select на Anbernic + Tab на Mac)
- `OskMode::Keyboard` ↔ `OskMode::InputEdit`
- В edit mode:
  - Курсор в тексте (char index + visual line/col)
  - ←→ → двигать cursor в тексте
  - ↑↓ → двигать между visual lines (если col=0 → конец предыдущей)
  - Y → delete before cursor
  - A → insert at cursor (+ long-press = UPPERCASE)
  - B → вернуться к keyboard mode
- Повторный Tab → back to keyboard mode
- HintBar показывает разные подсказки для режимов:
  - keyboard: `[Tab] Edit [A] Char [Y] Del [X] Add [B] Back`
  - edit: `[Tab] Done [↑↓←→] Move [Y] Del [A] Char [X] Add`

### 5. Font ×3 в input поле в edit mode
- `FONT_BODY * 3.0` в edit mode
- Визуальный cursor (мигающая вертикальная полоса)
- Keyboard grid становится dimmed в edit mode

**Новые структуры:**
- `OskMode { Keyboard, InputEdit }`
- `NEWLINE` (`'\n'`) клавиша в special row
- `visual_lines()` / `char_to_visual()` / `visual_to_char()`
- `chars_per_line` вычисляется из ширины input field

**Тесты:** 25 passed (добавлены: `test_move_cursor_up_down_across_logical_lines`, `test_visual_lines_basic`, `test_visual_scroll`, `test_newline_char`, `test_insert_at_cursor_in_edit_mode`, `test_delete_before_cursor`, `test_vertical_col_preservation`)

---

## [2026-07-25] feat | OSK: hold-repeat, long-press capital, переключение языка (EN/RU)

**`on_screen_keyboard.rs` переписан:**

- **Hold-repeat**: удержание стрелок → повтор движения с wrap-around.
  - initial delay: 0.35s, repeat period: 0.07s (~14 chars/sec).
  - смена направления сбрасывает таймер.
- **Long-press A**: удержание A > 0.4s → capital letter, < 0.4s → lowercase.
  - Специальные символы (DEL, Lng, spc, ~) не зависят от длительности.
- **Переключение языка**: отдельная кнопка `Lng` в каждом layout.
  - EN: qwerty + path punctuation (`/ - . _`)
  - RU: йцукен + path punctuation
  - `Lang::toggle()` переключает EN↔RU, при этом cursor сбрасывается в 0,0.

**`draw_keyboard_input` обновлён:**
- В заголовке показывается текущий язык: "Add Project (EN)" / "Add Project (RU)"
- При long-press курсорная ячейка подсвечивается жёлтым (preview uppercase).
- Специальные клавиши отображаются как текст: `DEL`, `Lng`, `spc`, `~`.

**Новые тесты:** 4 (hold_repeat_timing, long_press_capital, lang_toggle, lang_toggle_via_activate, backspace_char_activation). Всего: **19 тестов.**

---

## [2026-07-25] fix | HintBar прижат к низу экрана на ProjectSelector и ModelSelector

**ProjectSelector — отдельный экран, первый при запуске:**
- Список recent projects + [+], последний выбранный выделен курсором
- A на проекте → Dashboard, A на [+] → KeyboardInput
- B → выход (если дефолтный проект уже установлен)

**KeyboardInput — отдельный экран:**
- Поле ввода пути сверху + полноэкранная on-screen клавиатура
- X = подтвердить путь → Dashboard
- B = назад в ProjectSelector

**Новые модули:**
- `on_screen_keyboard.rs` — OskState: 5×10 grid, path-optimized charset, D-pad navigation (↑↓←→)
- `project_manager.rs` — ProjectManager: recent projects (max 10), default project, persist в `~/.pi-link/config.json`

**Dashboard (упрощён):** секция ProjectPath удалена.

**Relay (pi_relay.py):**
- Удалён `--no-session` из default PI launch command
- Добавлен `--cwd PATH` аргумент

---

## [2026-07-28] deploy | Cross-compile + WiFi deploy + wiki build sections

**Сборка:** `cargo zigbuild --release --target aarch64-unknown-linux-gnu` (~2.5 мин, 8.2 MB ELF aarch64 stripped). macOS: `cargo build --release` (~70 сек, 4.4 MB Mach-O).

**Деплой:** scp по WiFi (`root@192.168.1.209`) — бинарь + PI-Link.sh + pilink.gptk. Старый бинарь сохранён как `.bak`.

**Wiki:** обновлён `device_cheatsheet.md` — добавлены подробные разделы:
- «Сборка для Anbernic (cross-compile)» с prerequisite и таймингами
- «Деплой на устройство» — WiFi и USB варианты, структура файлов
- «Сборка для macOS (тестовый запуск)» — build + relay + `PI_LINK_PLATFORM`
- Убран старый раздел «Mac локальный тест» (контент перенесён, без дублирования)

## [2026-07-28] fix | Anbernic connection — multiple mount points + relay lifecycle

**Критическое открытие:** На ROCKNIX есть **3 отдельных устройства**, каждый из которых имеет свою копию `PI-Link.sh`:
- `/roms/` — **основной mount** (EmulationStation читает отсюда)
- `/storage/roms/` — внешняя SD-карта
- `/storage/games-internal/roms/` — внутренняя память

ES recovery XML (`PI-Link.xml`) ссылается на `<path>./PI-Link.sh</path>`, что резолвится в `/roms/ports/PI-Link.sh` — корневой файл, а не в подпапку `pilink/`!

**Деплой-алгоритм (6 локаций):**
1. `scp` основного `PI-Link.sh` → `/roms/ports/PI-Link.sh`
2. Извлечь текущий IP: `grep "export PI_RPC_HOST" | sed 's/.*="//;s/"$//'`
3. `cp` + `sed "s/$OLD/$NEW_IP/"` для всех 6 мест
4. Перезапуск relay (CLOSE_WAIT соединения блокируют порт)

**pi-deploy** алиас обновлён: build → kill old relay → scp binary/script → IP sed → restart relay

---

## [2026-07-28] fix | Smart PI_RPC_HOST default (platform-aware)

**Проблема:** На Mac приложение по умолчанию пыталось подключиться к `192.168.1.2` (IP Mac с точки зрения Anbernic), хотя relay работает на `127.0.0.1`. ModelSelector показывал «PI relay unreachable».

**Решение:** Дефолт `PI_RPC_HOST` теперь зависит от платформы:
- Mac → `127.0.0.1`
- Anbernic → `192.168.1.2`

Реализован via `platform::Platform::default_rpc_host()` в `platform.rs`, используется в `session.rs::RpcConfig::default()` и в error-сообщении ModelSelector (`app.rs`).

**Wiki:** обновлена таблица «Переменные окружения PI Link» в `device_cheatsheet.md`.

**Алиасы:** добавлены в `~/.zshrc`: `pi-relay-up`, `pi-relay-kill`, `pi-deploy`.

**Исправление "PI relay unreachable" на Anbernic:**
- Причина: IP Mac в WiFi — `192.168.1.120`, а не `192.168.1.2`
- Решение: `PI-Link.sh` ЖЁСТКО задаёт `export PI_RPC_HOST="192.168.1.120"` (export ДО source PortMaster контролов, до запуска gptokeyb и бинаря)
- **Критически важно:** `export PI_RPC_HOST` должен быть в PI-Link.sh, а не в env — PortMaster source-ит control.txt/device_info.txt/get_controls которые могут сбрасывать env
- Обновлён алиас `pi-deploy`: автоопределяет Mac IP через `ipconfig getifaddr en0` и прописывает его в PI-Link.sh на устройстве
- Добавлена секция troubleshooting "unreachable" в wiki с командами для обновления IP

---

## [2026-07-25] fix | CursorList scroll drift — absolute formula + measured pitch

**Проблема:** При длительной навигации ↑/↓ накапливалась ошибка скролла, курсор уходил за пределы экрана. Плюс при каждом нажатии — осцилляция (список прыгал туда-сюда).

**Корни:**
1. Формула `cursor * assumed_row_h` — расхождение с реальной высотой виджета.
2. `ui.cursor().min.y` внутри ScrollArea = viewport-координата → feedback loop.

**Решение:**
- Формула абсолютная: `(cursor + 0.5) * row_pitch`, пересчёт каждый кадр.
- Pitch = `y_start[1] - y_start[0]` (scroll-invariant, меряется в том же проходе).
- Кешируется с инвалидацией по изменению Body font size.
- ModelSelector упрощён: курсор = cyan текст (ACCENT) вместо background + padding.

**Преимущества:** null drift, O(1), нет feedback loop.

**Файлы:** `cursor_list.rs`, `model_selector.rs`

---

## [2026-07-24] restructure | Wiki rebuilt following Karpathy pattern

**Что сделано:**
- Перестроена wiki по концепции из [Karpathy's gist](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f)
- 3 слоя: raw sources (immutable) → wiki (agent-maintained) → schema (AGENTS.md)
- index.md — навигация + метрики + table of frequent questions
- device_cheatsheet.md — 80 строк вместо 860 (~10× экономия токенов)
- Добавлены: pi_rpc_protocol.md, pi_link_architecture.md, rpc_client_implementation.md

**Экономия токенов:**
- Было: агент читал `anbernic_setup.md` (860 строк) каждый раз
- Стало: `wiki/index.md` (80 строк) + нужная страница (100-150 строк) = ~180-230 строк
- Прогноз: **5-10×** меньше токенов на типичный запрос

**Установка:**
- Obsidian 1.12.7 устанавливается через brew (в фоне)
- Schema (AGENTS.md) обновлён с инструкциями для агента

---

## [2026-07-24] init | Initial wiki created

**Что сделано:**
- Создана папка `wiki/` в корне проекта
- Созданы первичные wiki страницы:
  - `index.md` — главный index
  - `pi_rpc_protocol.md` — перенесено из anbernic_setup.md §10
  - `pi_link_architecture.md` — архитектурный обзор
  - `tasks.md` — обзор задач

**Причина:**
- Пользователь заметил: anbernic_setup.md стал слишком большим (860 строк)
- Задача: оставить в anbernic только то, что связано с устройством
- Остальное — в wiki структуру

---

## [2026-07-23] commit | Task 05 completed

**Коммит:** `06e1d62 fix(ui): Pin hint bar to bottom edge + center + button + real model init`

**Что сделано:**
- Hint bar прижат к нижнему краю (не сразу под кнопкой)
- Кнопка [+] центрирована
- Model/Token показываются только после handshake (не placeholders)

---

## [2026-07-23] commit | ModelSelector UI overhaul

**Коммит:** `83760bc ui(task05): Dashboard sizing + ModelSelector cursor nav + bigger hints`

**Что сделано:**
- ModelSelector: разделение `selected` (★) и `cursor` (→)
- Wrap-around навигация
- Auto-scroll с курсором в центре

---

## [2026-07-23] commit | PTY relay fix

**Коммит:** `986fd18 fix(task05): PTY relay, auto-init models, Mac text fallback`

**Что сделано:**
- PI daemon требует PTY (не pipe) — написан PTY relay на Python
- Авто-handshake при коннекте (get_state + get_available_models)
- Mac fallback: text input если STT недоступен

---

## [2026-07-23] commit | Real PiRpcClient

**Коммит:** `3ddfd74 feat(task05): Real PI RPC client with JSONL over TCP`

**Что сделано:**
- Заменён stub PiRpcClient на реальную реализацию
- JSONL over TCP (через PTY relay на Mac)
- Streaming text_delta → Session
- Agent_settled → Done
- Auto-reconnect

---

## [2026-07-22] project | PI Link branding

**Что сделано:**
- Ребрендинг STT-порта в «PI Link»
- Оставлена только int8-модель для STT

---

*End of log*

## [2026-07-24] feat | Two-phase loading indicator

- `ModelAvailability` теперь имеет 2 фазы: `ConnectingRelay` и `StartingPi`
- ASCII-спиннер (`|/-\` вращается) показывается во время ожидания подключения к PI
- Текст меняется: "Connecting to PI relay" → "Starting PI daemon [Ns]"
- `SPINNER_GLYPHS` и `SPINNER_FPS` в theme.rs
- Функции `draw_loading_area()` и `animate_spinner()` в app.rs
- Таймаут увеличен до 15 сек (PI daemon стартует ~8s на macOS)

## [2026-07-24] fix | ModelSelector scroll offset (Pixel font issue)

**Проблема:**
При входе в ModelSelector после подключения PI (из Dashboard) список моделей был пустой.
При входе в ModelSelector до подключения — всё работало.

**Причина:**
`MODEL_SELECTOR_ROW_H = 22.0` (захардкожено), но реальная высота строки Press Start 2P ≈ 14-15px.
При `cursor=231`: `scroll_offset = (231 - 8) × 22 = 4906px`
Реальная высота контента ≈ 277 × 15 ≈ **4155px**
**4906 > 4155** → ScrollArea улетает за пределы → пустота.

**Фикс:**
1. Измерение реальной высоты строки через `ui.fonts()` перед расчётом offset
2. Clamp `scroll_offset` по `content_size_y` (измерено после рендера)
3. Поле `content_size_y: f32` в `CursorList` для отслеживания реальной высоты

**Файлы:** `cursor_list.rs` — добавлено измерение + clamp

## [2026-07-24] refactor | HintBar + retro pixel font

- Extracted hint bar into reusable `HintBar` component (`src/hint_bar.rs`)
- Added "Press Start 2P" pixel font (Latin + Cyrillic)
- All four modes (Dashboard, ModelSelector, SessionView, NewSession) share the widget
- Built-in button sets: `HINT_NAVIGATE`, `HINT_SELECT_BACK`, `hint_scroll_back`, `HINT_VOICE`, `HINT_TEXT`
- Retro console colour palette with cyan accent

## [2026-07-24] refactor | UI component decomposition (a146443)

- **CursorList<T>** — generic scrollable list, wrap-around cursor
- **ModelSelector** — built on CursorList, renders list of models
- **ScreenHeader**, **ConnectionDot**, **PulsingDot** — unified header on all screens
- **ModelAvailability** enum in session.rs (Connecting/RelayUnavailable/Available)
- **Handshake tracking**: `first_poll_at`, `models_handshake_done`, 10s timeout
- All 4 modes now render ScreenHeader consistently top-right with connection dot
- Refactored draw_model_selector, draw_session_view, draw_header
- ~200 lines of inline code extracted from app.rs, ~30 magic constants removed
- New wiki page `ui_components.md`

## [2026-07-24] style | HintBar + Press Start 2P font (4680ab4)

- Reusable HintBar widget, built-in button sets
- Press Start 2P pixel font embedded, supports Latin+Cyrillic
- All magic constants centralized in theme.rs with documented names
- FONT_TITLE=12, FONT_HINT=16, HINT_BAR_HEIGHT=48


## [2026-07-29] fix | Dashboard: устранено наложение сессий через ScrollArea + vertical layout

**Проблема:** В `draw_session_list()` использовался ручной расчёт координат (`y_offset`, `allocate_exact_size` с ручным scroll), что приводило к наложению рядов друг на друга.

**Решение:** Переписан метод с использованием чистого egui `ScrollArea::vertical()` + `ui.spacing_mut().item_spacing.y = SESSION_ROW_SPACING`.

Ключевые изменения:
- Убран ручной `y_offset` и pixel-based `session_scroll`
- Используется `ScrollArea::vertical()` с `max_height(SESSION_LIST_MAX_H)`
- Автопрокрутка к курсору через `ui.scroll_to_rect(row_rect, None)`
- Поле `Dashboard.session_scroll: f32` удалено (больше не нужно)
- Добавлена функция `truncate_str(text, max_chars)` для безопасного урезания UTF-8

**Файлы:** `src/dashboard.rs` (полная перезапись), `src/app.rs` (убрать `session_scroll`)

**Тесты:** cargo build --release ✅

## [2026-07-29] refactor | Dashboard: идиоматичный egui::Frame для списка сессий

**Проблема:** Рамки сессий перекрывались из-за ручного `allocate_exact_size` + рисование painter поверх.

**Решение:** Переписано с использованием встроенного `egui::Frame`, который автоматически учитывает stroke в своих размерах.

**Ключевые изменения:**
- Убраны `allocate_exact_size` + `painter().rect()`
- Используется `Frame.show()` который сам выделяет место с учётом stroke, rounding, margins
- Простой вертикальный layout с `ui.add_space()` между сессиями
- Авто-скролл к курсору через `ui.scroll_to_rect()`

**Файлы:** `src/dashboard.rs`

## 2026-07-29 — Ithaca font as primary

**Событие:** Добавлен шрифт Ithaca (`Fonts/ithaca-font/Ithaca-LVB75.ttf`) как основной шрифт темы; Press Start 2P остался fallback.

**Изменения:**
- `stt-comparator/assets/fonts/Ithaca-LVB75.ttf` — скопирован из `Fonts/ithaca-font/`
- `stt-comparator/src/main.rs` — регистрация обоих шрифтов, Ithaca первым в Proportional/Monospace
- `wiki/ui_dashboard_layout.md` — обновлён раздел "Шрифт"

## 2026-07-29 — Per-font base size dictionary (font scaling)

**Событие:** В `theme.rs` добавлен словарь базовых размеров шрифта (по имени шрифта); все `FONT_*` константы масштабируются относительно базового размера активного шрифта. Ithaca базовый размер=16, Press Start 2P=12.

**Изменения:**
- `stt-comparator/src/theme.rs` — `ActiveFont` enum, `ACTIVE_FONT` const, `font_base_size()`, `font_base_size_by_name()`, `FONT_BASE`, `SCALE`, `scaled()` const fn; `FONT_*` стали `scaled(...)`. Тесты добавлены.
- `stt-comparator/src/main.rs` — primary font name берётся из `theme::ACTIVE_FONT.name()` (синхронизация регистрации шрифта и базового размера).
- `wiki/ui_dashboard_layout.md` — раздел «Шрифт» расширен блоком «Базовый размер шрифта (font scaling)».

## 2026-07-29 — Glyph scaling (half-growth for utility symbols)

**Событие:** Служебные глифы (стрелки ↑↓←→, указатели ❯/⎾/★/▶) теперь масштабируются с половиной коэффициента роста (`GLYPH_SCALE`), чтобы не доминировать над текстом при смене шрифта.

**Изменения:**
- `stt-comparator/src/theme.rs` — `GLYPH_SCALE`, `glyph_scaled()`, `FONT_GLYPH_BODY/SMALL/HINT`, `is_glyph_key()`. Восстановлены базовые размеры Ithaca=16, PressStart2P=12 (были случайно сбиты на 24/8). Тесты `glyph_tests`.
- `stt-comparator/src/hint_bar.rs` — `[key]` рендерится glyph-размером если `is_glyph_key(key)`.
- `stt-comparator/src/app.rs` — `❯` (FONT_GLYPH_BODY), `⎾` (FONT_GLYPH_SMALL).
- `stt-comparator/src/model_selector.rs` — префикс-глиф `★`/`→`/`▶` отделён от текста модели в две метки (prefix=FONT_GLYPH_BODY, text=FONT_BODY).

## 2026-07-29 — Fix crash при скроллинге сообщений сессии

**Событие:** Краш (SIGABRT/Rust panic) при скроллинге по списку сообщений внутри сессии. Воспроизведён детерминированно. Две причины:

1. **Гонка пагинации** `draw_session_view` (`app.rs`): `&session.messages[start..end]` с `start = session_scroll*4`, `end = min(start+4, len)`. Если `current_session` асинхронно заменили более коротким списком (streaming/reload), `session_scroll` остаётся устаревшим → `start > end` → panic "slice index starts at N but ends at M".
2. **Срез по байтам** `&msg.content[..300]` (render_message ToolResult, `app.rs`) и `&prompt[..57]` (`session.rs`) → panic "byte index N is not a char boundary" при мультибайтном UTF-8 (Cyrillic/CJK/emoji), когда N попадает внутрь символа.

**Изменения:**
- `src/session.rs` — добавлен `pub fn truncate_at_char_boundary(s, max_bytes) -> &str` (откат к ближайшей char-boundary). `prompt[..57]` → безопасный срез. Тесты: multibyte (Chinese/Cyrillic), shrinking-list paging.
- `src/app.rs` — `draw_session_view`: защитный clamp `session_scroll` к `max_first = (n-1)/PAGE_SIZE` перед срезом; `&msg.content[..300]` → `truncate_at_char_boundary(.., 300)`.

**Проверка:** cargo test 42 passed; паники больше не воспроизводятся.

## 2026-07-29 — Multi-harness: persistent режим relay + эксперимент по реконнекту

**Контекст:** Дизайн «один тёплый PI-harness на проект» (переключение пути = переподключение к уже запущенному PI, без restart). Главный риск — сохраняет ли `pi --mode rpc` сессию через реконнект клиента.

**Эксперимент (главный риск снят):** Написан отдельный persistent-relay (`_stage/relay/pi_relay_persistent.py`, PI спавнится один раз, переживает disconnect) + probe (`_stage/relay/reconnect_probe.py`). Результат: `get_state.sessionFile` **одинаков до/после disconnect и после follow_up** → PI держит живую сессию, пока PTY-bridge не убивает процесс.

**Реализация persistent-режима в `pi_relay.py`:**
- Добавлен флаг `--persistent` (требует `--cwd`).
- `relay_with_pty` разобьён на переиспользуемые примитивы: `_spawn_pi` (fork+exec PI в PTY), `_flush_leftover_and_scan` (handshake → PI, session scan → клиент), `_bridge_loop` (select-мост, НЕ убивает PI), `_reap_pi` (terminate+reap).
- Default-режим (без `--persistent`) — поведение идентично оригиналу (один PI на клиента, kill на disconnect). Проверено: get_state OK.
- Persistent-режим — PI спавнится один раз, на disconnect клиента relay возвращается в `accept()` не убивая PI; простаивающий stdout дренируется (`_drain_pty`). Проверено: sessionFile стабилен через реконнект.
- Idle-дрейн PTY чтобы тёплый PI не блокировался на полном буфере без клиента.

**Файлы:** `_stage/relay/pi_relay.py` (рефактор + `--persistent`), `_stage/relay/pi_relay_persistent.py`, `_stage/relay/reconnect_probe.py`, `wiki/pi_link_architecture.md` (раздел «Режимы relay»).

**Дальше:** app-сторона — connect-by-cwd + registry harness-ов + UI индикаторы running/stopped.

## 2026-07-29 — Multi-harness app-side (registry + connect_by_cwd + UI + lifecycle)

**Контекст:** Workflow `multi_harness_app_side` упал по токен-бюджету без коммитов (агенты только читали контекст). Реализовано напрямую (token-efficient, т.к. кодбейз уже в контексте) в порядке зависимостей.

**Шаг 1 — `harness_registry.rs`:** модуль discovery. Registry `~/.pi/agent/harnesses/<sanitized-cwd>.json`. `is_harness_running` = pid жив И порт слушает (защита от pid-reuse; stale удаляются). `free_port`, `pid_alive` (`kill -0`), `port_listening`. Hand-rolled JSON. 6 тестов.

**Шаг 2 — `PiRpcClient::connect_by_cwd` (session.rs):** reattach к запущенному harness или spawn `pi_relay.py --persistent` на free-port + ждать + handshake. `config.host/port` → порт harness (poll авто-реконнектит к harness). `stop_harness`, `spawned_harnesses()`. `poll()` авто-коннект гейтится `project_path`.

**Шаг 3 — UI + lifecycle (app.rs/project_manager.rs/hint_bar.rs):** project selector ●/○ индикатор running, выбор → `connect_by_cwd`, `stop_harness_on_exit` toggle (Tab) + cleanup on exit (B), Y=stop harness. Hint bar обновлён.

**Проверка:** cargo build + 49 тестов (+1 ignored integration: stub-relay spawn→reattach→stop). App больше не авто-коннектится к 9900 на старте — ждёт выбора проекта.

**Коммиты:** feat(harness) registry / feat(rpc) connect_by_cwd / feat(ui) indicators+lifecycle / feat(rpc) gate auto-connect + integration test.

## 2026-07-29 — Dispatcher: универсальный control plane для multi-harness

**Контекст:** Универсальный дизайн — один dispatcher (на Mac, вручную / позже launchd) управляет всеми per-project persistent harness-ами. App на обеих платформах коннектится к нему на `PI_RPC_HOST:9900` при старте; переключение проекта = запрос к dispatcher → port → connect к harness. Не нужно предварительно запускать relay руками для каждого проекта.

**`_stage/relay/pi_dispatcher.py`:** JSONL control-сервер. `harness_request{cwd}` (spawn `pi_relay.py --persistent` если надо, вернуть `harness_info{port,status,pid}`), `harness_stop`, `harness_status`, `harness_list`, `ping`. Multi-client select-loop. На SIGTERM убивает все harness-ы. Smoke-тест: ping/request/status/list/stop ✓.

**App (session.rs):** `dispatcher_rpc` (one-shot JSONL к `dispatcher_host:dispatcher_port` = snapshot `PI_RPC_HOST:PI_RPC_PORT`). `connect_by_cwd` → `harness_request` → connect к `<dispatcher_host>:<port>`. **Fallback**: dispatcher недоступен → локальный spawn + reattach к registry (Mac dev convenience). `stop_harness`, `harness_status`, `dispatcher_harness_list` через dispatcher; fallback на локальный kill. UI: индикаторы ●/○ кэшируются из `harness_list` (throttle 1.5с).

**Проверка:** dispatcher видит app-клиенты (harness_list для индикаторов). 49 тестов + ignored integration (fallback reattach) зелёные.

**Запуск:** `python3 _stage/relay/pi_dispatcher.py --port 9900` на Mac, затем `cargo run` (Mac) или app на Anbernic с `PI_RPC_HOST=<mac-ip>`.

## 2026-07-29 — Dispatcher обязателен; убран local-spawn fallback

**Контекст:** Локальный fallback (spawn relay в app при недоступном dispatcher) нарушает логику — app не должен spawn-ить relay. Dispatcher — единая точка управления на обеих платформах.

**Изменения:**
- `session.rs`: `connect_by_cwd` — dispatcher-only. Если недоступен → `RpcState::Error("PI dispatcher not running at H:P — start it: python3 _stage/relay/pi_dispatcher.py --port P")`, ничего не spawn-ит. Удалён `spawn_local_harness`, `spawned_harnesses` (поле+метод), импорт `Command`. `stop_harness` — dispatcher-only.
- `app.rs`: project selector показывает красный баннер «✗ PI dispatcher not running — start it on the host: python3 _stage/relay/pi_dispatcher.py --port N» если `dispatcher_harness_list` вернул None. Exit cleanup использует `dispatcher_harness_list` + `stop_harness` (через dispatcher), не локальный registry.
- Тест: `connect_by_cwd_errors_when_dispatcher_unreachable` (заменил obsolete stub-relay integration test).

**Проверка:** 50 тестов зелёные. App без dispatcher стартует чисто (баннер в project selector).

## 2026-07-30 — Новая wiki-страница: [[system_startup]] (runbook запуска системы)

**Контекст:** Информация о запуске системы была разбросана по [[device_cheatsheet]] и устарела — алиас `pi-relay-up` вручную изменён: теперь запускает **dispatcher** (`pi_dispatcher.py --port 9900`), а не старый `pi_relay.py`. Архитектура сменилась на control plane (dispatcher → per-project persistent harness-ы).

**Создано:** `wiki/system_startup.md` — единый runbook:
- §1 Dispatcher relay: полная команда + алиас `pi-relay-up` (обновлён → dispatcher)
- §2 Запуск app на Mac: `cargo build --release` + `pi-relay-up` + `./pi-link`
- §3 Деплой на Anbernic: полный ручной деплой + алиас `pi-deploy` (с предупреждением: запускает старый `pi_relay.py`, а не dispatcher)
- §4 Вспомогательные алиасы (`pi-relay-kill`)
- §6 Типовой порядок запуска системы
- §7 Диагностика запуска
- §8 Примечания (legacy `pi_relay.py` всё ещё используется dispatcher-ом как harness)

**Обновлено:**
- `wiki/index.md`: добавлена ссылка на [[system_startup]] в каталог + быстрые ответы + метрики/дата
- `wiki/device_cheatsheet.md`: секция «Алиасы в ~/.zshrc» помечена предупреждением об устаревании + ссылка на [[system_startup]]; «Terminal 1: PTY relay» → «Dispatcher relay (control plane)»

**⚠️ Замечание:** `pi-deploy` в конце запускает `pi_relay.py`, а не dispatcher — рассинхрон с новой архитектурой. Задокументировано как предупреждение; рекомендуется после `pi-deploy` делать `pi-relay-kill` + `pi-relay-up`, либо обновить алиас `pi-deploy`.

## 2026-07-30 — Диагностика SessionView + логирование session_messages

**Контекст:** SessionView иногда показывает «Loading session…» вместо сообщений. Нужна диагностическая информация для поиска корневой причины.

**Добавлено логирование:**
- **`session.rs`**: `load_session_messages()` — state, loading_history, pending_load, deferred; `send_session_messages_request()` — req_id; `poll()` disconnect/read error — loading_history; reconnect — file_path resend; `handle_get_messages_response()` — json_len, stale response detection, zero messages warning, current_session None warning; `send_raw()` — stream=None + loading_history alert
- **`pi_relay.py`**: `read_session_messages()` — file path, file_size, messages count, ERROR; `_bridge_loop()` — intercept + response size; TCP disconnect — unprocessed bytes in sock_buf

**Создано:** `wiki/session_view_debug.md` — справочник:
- Поток данных App → Relay → Файл
- Лог-маркеры app side (9 маркеров)
- Лог-маркеры relay side (6 маркеров)
- 6 типичных failure modes с логами и решениями
- Быстрая диагностика (5 команд)

**Обновлено:** `wiki/index.md` — добавлена ссылка на [[session_view_debug]] в каталог + быстрые ответы.

**Коммит:** `feat(session): add session_view debug logging + wiki page`

## 2026-07-30 — feat(markdown): GFM tables (0911668)

- **Event**: Markdown-таблицы теперь рендерятся как egui::Grid (ENABLE_TABLES, table_rows accumulator, render_table_cell с break_anywhere)
- **Root-cause находки**: (1) ui.separator() внутри Grid занимает ячейку сетки → сдвиг колонок; (2) egui Grid хранит ширины колонок по Id с предыдущего кадра → общий Id = пинг-понг ширин, overflow за край. Фикс: уникальный Id (msg_idx, table_count)
- **Files**: stt-comparator/src/app.rs, src/bin/md_dump.rs (debug-утилита дампа событий pulldown-cmark), wiki/markdown_rendering.md

## [2026-08-01] refactor | FontFamilyDef + FontSizeRole: per-font base_size + per-context multipliers

**Проблема:** Старая система (`ActiveFont` enum, `scaled()`, `FONT_BASE`, `REFERENCE_BASE`) использовала один `FONT_BASE = 16.0` для всех шрифтов. Заголовки (screen-header, dialog) использовали `.strong()` на Proportional (синтетический bold из F77Minecraft), `PiLinkBaseFont_bold` (PixeloidSansBold) загружался но **нигде не рендерился**. Сессионные сообщения использовали тот же шрифт что и UI chrome.

**Решение:**

### 1. FontFamilyDef + FontSizeRole (theme.rs)
- `FontFamilyDef { base, family, bold }` — каждый TTF со своим `base_size`
- `FontSizeRole` enum (Body/Small/Micro/Title/Heading/Hint/Huge/Keycap/KeycapGlyph/InputText/Code) — коэффициенты `ref/12.0` сохраняющие старые пропорции
- `size(role) = base * role.mult()`, `font_id_at(role)`, `bold_font_id_at(role)`
- Все `FONT_*` константы пересчитаны: `FONT_BODY = UI.size(Body)`, `FONT_HEADLINE = HEADING.size(Heading)`, и т.д.
- Старый код удалён: `ActiveFont`, `font_base_size()`, `font_base_size_by_name()`, `FONT_BASE`, `REFERENCE_BASE`, `SCALE`, `scaled()`, `FONT_FAMILY_BOLD`

### 2. Три семейства шрифтов (main.rs)
| Семейство | Шрифт | base | egui Name | Назначение |
|---|---|---|---|---|
| UI | F77 Minecraft | 16.0 | UiFont | UI chrome (hint bar, dashboard, keyboard) |
| HEADING | Ithaca | 16.0 | UiHeadingFont | Заголовки (screen-header, dialog) |
| MSG | HomeVideo | 16.0 | msg_regular | Тело сообщений |
| MSG_BOLD | HomeVideoBold | 16.0 | msg_bold | Bold в markdown |

### 3. screen_header → Ithaca (screen_header.rs)
- `.strong()` + `FONT_TITLE` → `heading_font_id(FontSizeRole::Heading)` — реальные Ithaca глыфы
- Heading mult = 18/12 = 1.5 → headline = 24px

### 4. Message font group (app.rs)
- `render_message` User/Tool/System → `theme::MSG.family` / `msg_font_id()`
- `render_markdown` regular → `theme::MSG.family`, bold → `theme::MSG.bold`, italic → `theme::MSG.family` (synth)
- Heading H1/H2/H3 → `theme::MSG_HEADING.size(FontSizeRole::Title)` × коэффициенты

### 5. Бэкап TTF в assets/fonts/
- Добавлены: HomeVideo, HomeVideoBold, Ithaca, ShylockNbpRegular

**Файлы:** src/theme.rs, src/main.rs, src/app.rs, src/screen_header.rs
**Тесты:** 46 passed ✅
**Wiki:** ui_dashboard_layout.md, markdown_rendering.md обновлены

---

## 2026-08-03 — Auto-discovery of project dirs from PI agent sessions

**Событие:** Добавлена автоматическая синхронизация списка проектов при запуске.

**Что сделано:**
- `pi_dispatcher.py`: новая команда `project_dirs` — сканирует `~/.pi/agent/sessions/`, извлекает `cwd` из первого JSONL каждой сессии, возвращает уникальный список директорий (отсортирован по mtime, самые свежие первые)
- `session.rs`: `PiRpcClient::fetch_project_dirs()` — RPC-запрос к dispatcher + парсинг ответа; `json_str_array_from()` — хелпер для парсинга массива строк из JSON
- `project_manager.rs`: `merge_discovered_dirs()` — мердж обнаруженных директорий с существующим списком (пользовательские пути сохраняются); `display_path()` — сокращение `$HOME` → `~` для отображения
- `app.rs`: однократный вызов `fetch_project_dirs()` при первом входе в ProjectSelector, использование `display_path()` в отрисовке

**Тесты:** 60 passed ✅ (+8 новых)
**Файлы:** _stage/relay/pi_dispatcher.py, src/session.rs, src/project_manager.rs, src/app.rs
**Wiki:** project_selector_ui.md обновлена

---

## 2026-08-03 — Fix token usage display: show last step context size, not cumulative total

**Событие:** Исправлено отображение токенов в SessionView/ScreenHeader.

**Проблема:**
- При подключении к сессии показывалась сумма контекстов всех запросов (20.3M/1M), а не размер контекста последнего шага (167k/1M)
- При повторном входе в сессию показывалась только сумма в долларах (last_tokens всегда был 0 из relay)

**Что сделано:**
- `pi_relay.py`: в `scan_and_send_sessions` извлекаем `usage.input + usage.cacheRead + usage.cacheWrite` из последнего assistant message как `last_tokens` (размер контекста последнего шага)
- `session.rs`: в обработчике `get_session_stats` больше не перезаписываем `token_usage.used` кумулятивным `tokens.total` — обновляем только стоимость
- `session.rs`: в `try_update_usage` считаем контекст как `input + cacheRead + cacheWrite` (без output), что отражает реальное использование контекстного окна

**Тесты:** 59 passed ✅ (1 pre-existing failure: dispatcher unreachable test)
**Файлы:** _stage/relay/pi_relay.py, src/session.rs

---

## 2026-08-12 — Split device_cheatsheet.md

**Event:** wiki restructure (extract)

Split `device_cheatsheet.md` (302 lines) into 3 atomic pages:
- `device_cheatsheet.md` → 168 lines (quick reference: connection, build, aliases, controls, env vars, STT, gotchas)
- `anbernic_deploy.md` → new page (~120 lines): WiFi/USB deploy, hardlinks, file structure, cover.png
- `anbernic_troubleshooting.md` → new page (~80 lines): "Address already in use", "PI relay unreachable", diagnostics

Updated: `wiki/index.md` (added 2 new entries, metrics 9→11 pages)

## 2026-08-11 — fix | VoiceInput: открытие меню останавливает запись

**Проблема:** В режиме голосового ввода (NewSession/TextInput на Anbernic) при активной записи (STT Listening) открытие меню InputActions (Y) не останавливало запись — микрофон продолжал захватывать, пока диалог открыт (update_engine не вызывается в диалоге, sherpa продолжает писать в буфер).

**Фикс (`src/app.rs`):** В обеих ветках `menu_open` (NewSession → `InputMenuTarget::NewSession`, TextInput → `InputMenuTarget::FollowUp`) перед установкой `Dialog::InputActions` вызывается `vi.stop()` — эквивалент нажатия A (флашит распознанный текст в `text_buffer`, сбрасывает движок). При `SttPhase != Listening` — no-op.

**Проверка:** `cargo check` ✅, `cargo build` ✅

**Wiki:** voice_input.md — раздел 4.

## 2026-08-11 — feat | victory signal (sound + haptics) on final agent answer

Добавлен модуль `victory.rs`: когда агент доходит до финального решения
(`agent_settled`, статус `Done`), приложение проигрывает победный аккорд (`assets/victory.wav` через `afplay`)
и дёргает Taptic Engine (хелпер `_stage/victory_tap/victory_tap`, два импульса). Работает только на macOS; на Anbernic (Linux) пропускается.
Защита от повторов (debounce ≥ 2 c) и от срабатывания при просмотре истории.

## 2026-08-13 — feat | sounds.rs: victory sound + Anbernic rumble (evdev FF_RUMBLE)

Переименование victory.rs → sounds.rs (единый модуль всех звуков/фидбеков).
Хаптика переведена с Mac Taptic Engine на вибромотор Anbernic:
RG35XX Pro (H700) имеет мотор, в Rocknix он открывается через joypad-драйвер
"rocknix-singleadc-joypad" ("H700 Gamepad", vendor 0x484B product 0x14DF)
с FF_RUMBLE на PWM2/PH2. Доступ: EVIOCSFF + EV_FF + EVIOCRMFF через
/dev/input/eventN. Sysfs PWM путь (RG353P) не работает на H700 (PWM2 занят).
Звук: WAV вшит в бинарник (include_bytes!), Mac=afplay, Anbernic=aplay/paplay.
Кросс-сборка aarch64: cargo zigbuild --release ✅. libc добавлен в зависимости.

## 2026-09-02 — Диагностика: отсутствуют OpenRouter модели на устройстве

- **Симптом**: ModelSelector на устройстве показывает только локальные провайдеры (qwen-free, kimi-free, nvidia-nim, locallan-llm).
- **Причина**: launchd демон не наследует API-ключи из ~/.zshrc; PI фильтрует провайдеров по auth (`if (!auth) return []`); auth.json пуст.
- **Страница**: [[models_availability_troubleshooting]]. Ключевой файл: pi-coding-agent chunk-OMWWHBTG.js (updateModelSnapshot), chunk-MNAIPA3J.js (getAvailable).

## 2026-09-02 — Фикс реализован: провижининг auth.json в install_daemon.sh

- `provision_auth()` (bun merge, idempotent, chmod 0600) вызывается в install/restart; OPENROUTER_API_KEY из env установщика → ~/.pi/agent/auth.json.
- Sandbox: merge сохраняет чужих провайдеров, идемпотентность (mtime не меняется), ротация ключа, skip без ключа — все ветки проверены.
- End-to-end: `env -i pi auth check` → ready; демон на пустом env отдаёт 388 моделей (openrouter 380) через harness_request → get_available_models.

## 2026-09-02 — Фикс: повторное включение автоскролла в SessionView

- **Симптом**: после скролла вверх автоскролл отключался, но скролл вниз до конца списка его не возвращал — стрим агента «убегал» вниз, пока не перезапустишь сессию.
- **Фикс**: в `draw_session_view` (app.rs) каждый кадр проверяется `should_reengage_auto_scroll(new_offset, content_h, viewport_h)` — egui клампит offset к контенту, поэтому «у низа» == `new_offset >= max_offset` (толеранс 1px). Клавиатура ↓/PageDown и колесо мыши покрываются единым пост-рендер чеком.
- Поведение: ↑/PageUp по-прежнему отключает following; возврат к низу (даже во время стрима) — включает снова. Короткие сессии (content < viewport) всегда pinned.
- Тест: `app::message_rendering_tests::test_should_reengage_auto_scroll` (зеркальный паттерн как session_page_slice).

## 2026-08-11 — SessionView paging: d-pad ←/→ + плечи L1/L2/R1/R2

- **pilink.gptk** (port/ и _stage/pilink/): `l1 = pagedown`, `l2 = pageup`, `r1 = pagedown`, `r2 = pageup` — верхнее плечо = pgDn, триггер = pgUp на обеих сторонах (лево-/праворукие). gptokeyb поддерживает l2/r2 напрямую (defaults: l2=home, r2=end).
- **app.rs SessionView (только Anbernic)**: d-pad ← = pageUp, → = pageDown (в дополнение к плечам); ↑/↓ — по строке как раньше. Mac не изменён.
- **Переключение зон** (Модель/Thinking в SessionView, фокус в Dashboard) на Anbernic перенесено с ←→ на **Y** (Backspace-канал). ←→ в Dashboard по-прежнему циклят фокус.
- **hint_bar.rs**: SessionView Anbernic показывает [←] PgUp [→] PgDn (стрелки) + [Y] Tab; метка pgUp на прочих экранах L1→**L2** (R1 pgDn без изменений — L1 дублирует).
- Сырцы: [[../anbernic_setup.md]] §9.4, [[device_cheatsheet]].

## 2026-08-11 — Hint bar: парные метки плеч L2/R2 pgUp, L1/R1 pgDn

- **hint_bar.rs**: `key_page_up()` → `"L2/R2"`, `key_page_down()` → `"L1/R1"` (Anbernic) — обе пары плеч на обеих сторонах; действует на всех экранах с pgUp/pgDn (hint_select_back, hint_voice, hint_text, hint_scroll_back).
- Регресс-тест `hint_bar::width_tests` (`anbernic_bars_fit_640px`, `mac_bars_fit_640px`): меряет фактическую ширину строки hint bar через egui layout_job с реальным шрифтом (F77 Minecraft, UiFont, 18px) против 640px. Ширины Anbernic: hint_voice 636px (самый tight), hint_select_back 583px, hint_session_text 542px — все влезают. Тест ловит переполнение при будущих сменах меток.
- Приём замера: сумма галий `[key]`+label + HINT_BAR_BUTTON_GAP(14)/KEY_LABEL_GAP(4)/PADDING_H(10×2) — та же арифметика, что в `show_inner`.

## 2026-09-03 — Сессии не зависят от клиента: detach без abort + никогда не останавливать харнесы

- **Баг**: при переключении проекта (B → ProjectSelector → другой проект) `connect_by_cwd` вызывал `close_session()` → `cancel()` → клиент отправлял старому харнесу `{"type":"abort"}` — агент turn на Mac убивался. Харнес сам persistent («keep the session alive»), убийца был только наш собственный abort.
- **Фикс**: новый `PiRpcClient::detach_session()` — финализирует локальный display-стейт БЕЗ abort-фрейма; `connect_by_cwd` использует его. Подписка relay на события переживает дисконнект — при reattach стриминг возобновляется.
- **Exit**: `stop_harness_on_exit` удалён целиком (поле ProjectConfig, пункт Settings, цикл stop при выходе). Харнесы никогда не останавливаются при выходе из приложения; ручная остановка — Y → Manage → Stop.
- Регресс-тест: `session::tests::detach_session_does_not_abort` (detach не трогает DisplayState — cancel поставил бы Cancelled + слал бы abort).
- Wiki: [[project_manager]], [[project_selector_ui]], [[pi_link_architecture]].

## 2026-09-09 — AnswerSelector: вопросы PI (ask_user_question) до устройства и рендер как в pi-клиенте

- **Цепочка была порвана в двух местах**: TS relay не биндил `uiContext` (расширение ask_user_question получало «no_ui» и молча отвечало ошибкой); Rust-клиент знал только «❓ title» в ленту, ответа не было.
- **Relay** (`extension_ui.ts` + harness.ts): порт RPC-mode `createExtensionUIContext` — select/confirm/input/editor → `extension_ui_request` по TCP, блокирующий промис, `extension_ui_response` → `__resolve`; fire-and-forget (notify/setStatus/setWidget/setTitle) — просто эмит; `__cancelAll()` при обрыве клиента. `bindExtensions({ uiContext, mode: "rpc" })`.
- **Клиент** (`session.rs`): `PendingDialog{id, method, title, options…}` + `send_ui_response_value/confirmed/cancelled` (после ответа display_state→Thinking, статус→Working).
- **Рендер** ([[answer_selector_ui]]): Mode::AnswerSelector — вопрос ACCENT_YELLOW bold, курсор ❯, «N. Label — desc» (первый em-dash делит label/описание), сторожевой ряд «Type something.» (локали) → free-form ответ (голос VoiceInput / OSK через InputMenuTarget::Answer). B на mandatory → warning; второе B = cancel диалога. confirm: A=Yes, B=No.
- Тесты: 11 новых в answer_selector.rs (парсинг опций/заголовка/сентинела, фазы). 2 падения (session connect_by_cwd, theme font_config_sizes) — pre-existing, падают и на HEAD.
- Build: cargo zigbuild aarch64 OK; bun tsc — ошибки только pre-existing в harness.ts (Model/getModel drift).

## 2026-09-16 — fix: new_session в TS relay (диктованная «новая сессия» дописывалась в старую)

- **Симптом** (с устройства): выбор «создать новую сессию» + диктовка — команда «выполняется», но вместо новой сессии в списке появляется продолжение последней (все промпты дня падали в один .jsonl, см. VideoStitcher 2026-09-15: 20 отдельных промптов за 16.09 в одном файле).
- **Причина**: `harness.ts` кейс `new_session` — TODO-заглушка: отвечал `{success:true, cancelled:false}` БЕЗ создания сессии. Харнес persistent → промпт уходил в его длинноживущую AgentSession.
- **Фикс** (`0df7248`): `handleNewSession()` — `__cancelAll()` диалогов, abort+dispose старой сессии, `createSession()` (вынесен из `start()`), перенос model/thinkingLevel, ответ `{previousSessionFile, sessionFile}`.
- **Деплой**: `install_daemon.sh install` (bun build --compile) — первый запуск завис на launchctl-шаге; бинарь собрался, демон поднят вручную `launchctl bootstrap gui/501 …plist`. Проверка: `{"type":"ping"}` → pong; harness-тест `new_session` вернул новый sessionFile ≠ previousSessionFile.
- Wiki: [[typescript_relay]] (баг №2). NB: `switch_session` всё ещё не реализован в harness.

## 2026-09-16 — Аудит relay-ts: switch_session, сломанный set_model, prompt-при-streaming

- **`set_model` был сломан всегда** (fix `65492f7`): harness деструктурировал несуществующий экспорт `getModel` из `pi-ai` → TypeError, все ответы с `error` (видно в логах демона). Фикс: `modelRuntime.getModel(provider, modelId)`.
- **`switch_session` реализован**: `SessionManager.open` + замена AgentSession; Rust-клиент сам добирает `get_messages`/`get_session_stats` после ответа. Тест: переключение на .jsonl → get_messages возвращает 2 сообщения, get_state показывает файл.
- **prompt при isStreaming**: вместо throw «Agent is already processing» (сообщение терялось) — очередь через `streamingBehavior: "followUp"`.
- **Мелочи**: пер-модельные thinking levels (`getSupportedThinkingLevels`), реальный `isCompacting` в get_state. tsc по relay-ts чистый.
- Деплой: пересборка демона вручную (bun build --compile → cp → `launchctl kickstart -k`), `install_daemon.sh install` зависает на launchctl-шаге — разбираться отдельно.
- Тестовые артефакты (`--tmp-pilink-newsession-test--`) удалены. Пустые сессии PI вычищает при stop harness — норм.

## 2026-09-16 — Клиент: Send проверяет реальный статус демона перед меню Steer/Follow-up

- **Проблема**: решение «меню Steer/Follow-up vs прямая отправка» принималось по локальному SessionStatus, который бывает протухшим (missed agent_settled, reconnect) → рассинхрон с демоном: клиент слал голый `prompt` в стримящего агента (раньше — потеря сообщения, теперь followUp-queue в ралее), или наоборот.
- **Фикс** (`db53d97`): при Send (FollowUp-путь: голосовой TextInput + OSK edit) клиент **всегда** шлёт `get_state` с id=`status-check`, stash текста в `pending_status_check_prompt`. Ответ (`handle_status_check_response`) синхронизирует локальный статус в обе стороны и отдаёт приложению `(text, is_streaming)` через `take_status_check_result()`.
- **Решение в app.rs** (`process_status_check_result`, вызов из `update()`): streaming → `Dialog::SendAsSteerOrFollowUp` (меню сохранено!), idle → `finalize_followup_send()` (drop input UI → `switch_session_live` в view mode → `send_message_smart`).
- **Fallback**: если ответ не пришёл за 2с (poll), используем старое поведение по локальному статусу; поздний ответ игнорируется (stash-флаг).
- Тест: `session::tests::status_check_syncs_stale_local_status` (3 кейса: stale Working→Done, stale Done→Working, late response). 110 passed, 2 pre-existing падения.
- Релей не менялся (`status-check` — обычный get_state с id). Релиз-бинарь aarch64 собран; деплой на устройство не выполнен (устройство офлайн).
