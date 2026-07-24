---
title: Tasks
tags: [tasks, status]
related: [[pi_link_architecture]], [[pi_rpc_protocol]], [[rpc_client_implementation]]
---

# Tasks — PI Link

> Обзор задач проекта. Полный текст в `TASKS/*.md`.

## Статус (2026-07-24)

| # | Task | Status | Description |
|---|---|---|---|
| 1 | Gamepad navigation test | pending | Тест навигации с геймпада |
| 2 | NewSession test | pending | Тест голосового ввода в NewSession |
| 3 | ModelSelector test | pending | Тест выбора модели |
| 4 | Persist draft | pending | Сохранение черновиков в файл |
| **5** | **Real PI RPC client** | **✓ DONE** | Реализован PiRpcClient с JSONL over TCP + PTY relay |
| 6 | AnswerSelector | pending | UI для ответов PI (extension_ui_request) |

## Task 05 — Real PI RPC client (✓ Done)

**Коммиты:**
- `3ddfd74` — Real PI RPC client
- `986fd18` — PTY relay fix, auto-init models
- `83760bc` — UI overhaul (ModelSelector, hint bar, button)
- `06e1d62` — Pin hint bar, center button, real model init

**Что сделано:**
- Реализован [[rpc_client_implementation#PiRpcClient|PiRpcClient]] (TCP JSONL client)
- Написан PTY relay для Mac (`_stage/relay/pi_relay.py`)
- Handshake при коннекте: `get_state` + `get_available_models`
- Streaming text_delta → Session → Done (agent_settled)
- Auto-reconnect при разрыве
- Token usage tracking
- UI правки: ModelSelector (cursor+selected), Dashboard (hint bar, button)

**Acceptance criteria (✓):**
- ✅ PiRpcClient подключается к PI daemon через TCP relay
- ✅ Отправка промпта → stream токенов → Done
- ✅ TokenUsage обновляется из streaming events
- ✅ Ошибки соединения отображаются в UI
- ✅ Автопереподключение
- ✅ Модель отправляется через set_model

**Дальнейшее развитие:**
- ⏳ Extension UI response (для Task 06 AnswerSelector)

## Task 06 — AnswerSelector (Next)

**Цель:** UI для ответов PI agent.

**Проблема:** PI agent может запрашивать выбор варианта через `extension_ui_request` (select/confirm). Нужен UI для этого.

**Что нужно:**
- Переход в Mode::AnswerSelector при `extension_ui_request` (select/confirm)
- UI: список опций, навигация ⇅, выбор A
- Отправка `extension_ui_response` обратно через PiRpcClient

**Связанные wiki:**
- [[pi_rpc_protocol#Extension UI]] — протокол
- [[rpc_client_implementation#handle_extension_ui]] — обработка событий

## Следующие шаги

1. **Task 06:** AnswerSelector (extension UI)
2. **Тестирование на Anbernic:** проверить что всё работает на реальном устройстве
3. **Оптимизация:** reconnection backoff, error handling
