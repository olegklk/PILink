---
title: Victory signal
tags: [ui, feedback, sound, haptics]
related: [ui_components]
---

# Victory signal

Когда агент **доходит до финального решения** (ответ завершён, статус сессии
`Done` — событие `agent_settled`), приложение воспроизводит короткий **победный сигнал**:

## Что происходит

1. **Звук** — проигрывается встроенный `assets/victory.wav`
   (мажорный арпеджио C5-E5-G5-C6, ~0.6 c) через `afplay`;
2. **Хаптика** — исполняется бинарник `_stage/victory_tap/victory_tap` (Taptic Engine,
   macOS), два импульса: `.alignment` + `.levelChange` через 180 мс.

Все вызовы — fire-and-forget, не блокируют поток RPC. Работает только на macOS;
на Anbernic (Linux, aarch64) фидбек пропускается (нет ни `afplay`, ни Taptic Engine).

## Debounce

Защита от двойного срабатывания: между двумя сигналами победы должно пройти
≥ 2 с (иначе повторные `agent_settled` не будут дублировать звонок).

## Стражи

- Воспроизведение только «вживую», при просмотреистории сессии (`view_mode` / `loading_history`) — пропуск.
- Триггер — только в `handle_agent_settled`, не в `agent_end`
  (`agent_end` приходит сразу после `settled` и дал бы дубль).

## Связанные страницы

- [[session]] — событие `handle_agent_settled`
- [[platform]] — платформенный guard `Platform::Mac`