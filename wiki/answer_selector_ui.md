---
title: AnswerSelector UI (вопросы PI)
tags: [ui, answer, extension, rpc]
related: [[extension_ui_protocol]], [[ui_components]], [[typescript_relay]], [[tasks]]
---

# AnswerSelector — рендер вопросов PI (Task 06)

> Полноэкранный режим ответов на вопросы агента (`ask_user_question` и любые
> `extension_ui_request` диалоги). Рендер повторяет оригинальный pi-клиент
> (см. `~/Desktop/Screenshot_questions.png`), адаптированный под тёмную тему
> PI Link. Реализовано 2026-09-09.

## Как вопрос доходит до устройства

Цепочка (была порвана в двух местах — см. [[extension_ui_protocol]]):

1. Агент вызывает тул `ask_user_question` (расширение
   `@juicesharp/rpiv-ask-user-question`).
2. Расширение в RPC-режиме (`ctx.hasUI`, `ui.custom()` → undefined) идёт по
   **rpc-fallback**: на каждый вопрос шлёт `ui.select(title, options)`;
   заголовок = `[Header] вопрос` + (опц.) preview-блоки; опции — строки
   `"N. Label — описание"` + авто-добавленный сторожевой пункт
   `"N+1. Type something."` (локализуется, en/ru/de/…).
3. **TS relay** (`extension_ui.ts`): `createExtensionUIContext()` эмитит
   `extension_ui_request` в TCP-сокет и блокирует промис до
   `extension_ui_response` с тем же `id` (`__resolve`); fire-and-forget
   (`notify/setStatus/setWidget/setTitle`) — просто эмит. При обрыве клиента
   `__cancelAll()` резолвит все открытые диалоги как cancelled (нет дедлоков).
4. **Rust-клиент** (`session.rs::handle_extension_ui`): select/confirm/input/
   editor → `PendingDialog { id, method, title, options, … }` +
   `SessionStatus::WaitingUserInput` + системное «❓ вопрос» в ленту.
5. `App::maybe_open_answer_selector()` (каждый кадр) открывает/обновляет
   `Mode::AnswerSelector` (+ `App::answer: Option<AnswerState>`).

Ответ уходит `send_ui_response_value(id, raw)` — **raw строка опции
эхом дословно** (rpc-fallback парсит `"N. Label — desc"` и считает
вне-списочное значение отменой). После ответа `display_state → Thinking`,
статус сессии → Working.

## Рендер (как в pi-клиенте)

```
[Auth method]                 ← chip, DIM
Какой фреймворк вы хотите…    ← вопрос, ACCENT_YELLOW, bold msg font
❯ 1. React                    ← курсор ACCENT; номер+label bold WHITE
      Популярная библиотека   ← описание, MUTED, отступ
  2. Vue
      Прогрессивный фреймворк
  3. Type something.          ← сторожевой ряд, ACCENT_PURPLE
```

- Заголовок парсится: `[chip]` + вопрос; preview-блоки (`\n\n--- N. …
  preview ---`) отрезаются — на 640px экране им нет места.
- Опция: первый `" — "` (em dash, 5 байт!) делит label/описание; префикс
  `N.`/`N)` срезается.
- Сторожевой ряд: последний ряд, чей label (без точки, lowercase) входит в
  `SENTINEL_LABELS` (Type something / Введите что-нибудь / …). Середине списка
  не считается — там это обычная опция.

## Поведение (Task 06)

| Ввод | List | Custom (голос/OSK) |
|---|---|---|
| ↑/↓ | курсор wrap | — |
| A | select: выбор опции; confirm: Yes | Rec старт/стоп (голос) |
| Y / Tab | — | Anbernic/Mac: меню Input (Send/Clear/Edit) |
| B | confirm → No; select → warning | warning |

- **Warning** «Choose an answer»: A/Y закрывают; **второе B** = отменить
  вопрос целиком (`cancelled: true`) — аварийный выход из дедлока.
- Сторожевой ряд: отправляется raw sentinel → расширение шлёт follow-up
  `input`-диалог → `replace_dialog()` на месте, фаза → Custom (голосовой
  движок не перезапускается).
- Свободный ответ: голос (Anbernic, `VoiceInput`) или текст (Mac, TextEdit).
  OSK-редактирование через существующий механизм `osk_edit_target`
  (`InputMenuTarget::Answer`): Edit → OSK, B → возврат текста, Send из OSK →
  отправка ответа.
- Multi-select вопросы идут как `input` со списком в заголовке; ответ
  свободным текстом («1,3») парсит расширение.
- confirm-диалоги: A=Yes, B=No (это тоже ответ, без warning).

## Файлы

| Файл | Что |
|---|---|
| `_stage/relay-ts/src/extension_ui.ts` | ExtensionUIContext мост (порт rpc-mode.js) |
| `_stage/relay-ts/src/harness.ts` | bindExtensions({uiContext, mode:"rpc"}), intercept extension_ui_response |
| `stt-comparator/src/answer_selector.rs` | AnswerState, парсинг, рендер, 11 unit-тестов |
| `stt-comparator/src/session.rs` | PendingDialog, DialogMethod, handle_extension_ui, send_ui_response_* |
| `stt-comparator/src/app.rs` | Mode::AnswerSelector, pickup, keys, InputActions Answer-arm |

## Связанные страницы

- [[extension_ui_protocol]] — формат request/response
- [[typescript_relay]] — куда вписан мост
- [[voice_input]] — компонент свободного ответа
- [[tasks]] — Task 06
