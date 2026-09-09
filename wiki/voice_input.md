---
title: VoiceInput — STT Timeout, Layout, Send Fix
tags: [ui, voice, stt, anbernic]
related: [[ui_components]], [[device_cheatsheet]], [[context_menu]]
---

# VoiceInput — Platform-Aware STT Timeout + Layout + Send Fix

> Обновление 2026-08-09. Три фикса для голосового ввода на Anbernic.

## 1. Убран таймаут загрузки STT модели

На Anbernic загрузка локальной STT модели (sherpa-onnx) занимает ~40 с.
Раньше `voice_is_usable()` возвращал `false` через 5 с таймаута
(`STT_LOADING_TIMEOUT_SECS`), и UI переключался на текстовый ввод
(`draw_text_edit_fill`). Но на Anbernic нет клавиатуры — fallback бесполезен.

`voice_is_usable()` и `voice_is_usable_text_input()` теперь учитывают платформу:

| Платформа | Поведение при `SttPhase::Loading` |
|---|---|
| **Mac** | `return false` сразу (STT недоступен, всегда текстовый ввод) |
| **Anbernic** | Ждём бесконечно, пока модель загрузится → `Ready` |

На обеих платформах `SttPhase::Failed(_)` → `return false`.

Константа `STT_LOADING_TIMEOUT_SECS` удалена из `theme.rs` (больше не нужна).

## 2. Добавлен ScreenHeader + исправлен layout VoiceInput

В режиме NewSession с голосовым вводом VoiceInput рисовался без ScreenHeader,
из-за чего статус-строка ("● LOADING MODEL" / "● READY") и текстовая область
начинались слишком высоко и перекрывались с контентом.

Теперь перед VoiceInput рисуется `ScreenHeader::new("✎ Voice Input")`,
аналогично режиму TextInput.

**Корень проблемы с перекрытием**: `VoiceInput::draw()` вычислял высоту
текстовой области из переданного параметра `available_size.y`, который
измерялся **до** рисования status header внутри самого VoiceInput.
Плюс `ui.set_height(text_h)` сжимал `max_rect` текущего Ui, но cursor
уже был сдвинут вниз — vertical block вылезал за пределы и перекрывался
с header.

**Фикс**: `VoiceInput::draw()` теперь вычисляет `text_h` из
`ui.available_size().y` (remaining **после** status header + padding),
убрал `set_height`/`set_max_height`, высота ограничена через
`ScrollArea::max_height(text_h)`. Параметр `available_size` убран
из сигнатуры — виджет сам измеряет оставшееся пространство.

## 3. Исправлена отправка текста через меню Send

В обработчике `Dialog::InputActions` → Send (idx=1) для `NewSession` и
`FollowUp` отсутствовало `self.dialog = Dialog::None`. После отправки
текста режим менялся на SessionView (`enter_session_view()`), но диалог
оставался открытым — меню InputActions рисовалось поверх SessionView.

Теперь `self.dialog = Dialog::None` вызывается:
- **NewSession Send** — после `start_session()` + `enter_session_view()`
- **FollowUp Send** (agent idle) — после `send_message_smart()` + `enter_session_view()`
- **NewSession Send с пустым текстом** — диалог закрывается без отправки

## 4. Открытие меню InputActions останавливает запись

> Обновление 2026-08-11. В режиме голосового ввода открытие меню при активной записи автоматически выключает запись.

**Проблема**: На Anbernic в `NewSession`/`TextInput` с работающим STT запись могла идти,
когда пользователь открывал меню InputActions (Y). Пока диалог открыт,
`handle_keys` ранне-возвращается (`is_in_dialog`), `vi.update_engine()` не вызывается,
но sherpa продолжает захватывать микрофон → в буфер попадал шум навигации по меню.

**Фикс**: В обеих ветках `menu_open` (NewSession → `InputMenuTarget::NewSession`,
TextInput → `InputMenuTarget::FollowUp`) перед установкой `self.dialog`
вызывается `vi.stop()`, если STT в фазе `Listening` — поведение эквивалентно
нажатию A для остановки записи (текст из движка флашится в `text_buffer`,
движок сбрасывается). Дальше запись пере-армируется пользователем клавишей A.

`stop()` сам безопасен: при `SttPhase != Listening` — no-op.

## Текстовое поле Mac — чёрный фон, заполнение фрейма

> Обновление 2026-08-01. `draw_text_edit_fill(ui, &mut buffer, hint)` —
> свободная функция в `app.rs` для рендера `TextEdit::multiline` на Mac.

- **Цвет**: фон `TEXT_INPUT_BG` (чёрный `rgb(8,8,12)`), текст `WHITE`. В egui 0.29 нет
  `TextEdit::background_color`, поэтому цвет задаётся через `ui.visuals_mut()`:
  `extreme_bg_color` + `widgets.{inactive,active,hovered}.{bg_fill,weak_bg_fill}`.
- **Заполнение**: `desired_rows` вычисляется из живой `available_height` (минус 20px inner
  margin `frame_panel`), `row_h = ui.text_style_height(Body)`. Раньше был фиксированный
  `TEXT_EDIT_DESIRED_ROWS` (=10) → поле занимало только верхнюю часть фрейма.
- Применяется в `Mode::NewSession` (fallback при недоступном STT) и `Mode::TextInput` (`draw_text_input`).

## 5. Live-форматирование текста во время записи (2026-09-09)

> Обновление: постобработка применяется **в реальном времени** во время записи, а не только после `stop()`.

**Проблема**: во время записи пользователь видел сырой текст от STT ("привет запятая мир точка"), а отформатированный результат появлялся только после остановки записи. Это сбивало с толку.

**Решение (Вариант D — кэширование)**: в `VoiceInput` добавлены поля `cached_display` и `cached_raw_len`. В `draw()` при изменении `engine_text` пересчитывается `cached_display = tp.process(&engine_text)`. Отображается `cached_display` вместо сырого `engine_text`.

**Ключевые детали**:
- Пересчёт только при изменении длины `engine_text` (не каждый кадр)
- Сброс кэша при `start()` и `clear_all()`
- При `stop()` кэш естественно сбрасывается (engine flushed → engine_text = "")
- `text_buffer` по-прежнему получает обработанный текст при `stop()` (двойная обработка безопасна — idempotent для уже обработанного текста)

**Эффект**: пользователь видит "Привет, мир." во время записи, а не "привет запятая мир точка".

### Фикс «удалить» удаляет всё после `\n` (2026-09-09)

**Проблема**: команда «удалить» иногда удаляла не последнее слово, а целое предложение или весь текст.

**Корень (два бага)**:
1. `pop_last_word()` использовал `rfind(' ')` — искал только пробел, не `\n`. Если текст содержал `\n` (после «новый абзац»), и после последнего `\n` не было пробела, `rfind` возвращал None → `self.s.clear()` → **весь текст удалён**.
2. `collapse_spaces()` вызывал `out.trim()`, который убирает trailing `\n`. Даже если `pop_last_word` сохранял `\n\n`, `trim()` их убирал.

**Фикс**:
1. `pop_last_word`: `rfind(|c| c.is_whitespace())` + если найден `\n` → `truncate(pos + 1)` (сохраняем `\n`), если пробел → `truncate(pos)` (удаляем пробел).
2. `collapse_spaces`: `trim()` заменён на trim только пробелов/табов (`' ' | '\t'`), `\n` сохраняются.

## 6. Фиксы постобработки (2026-09-09)

> Три бага в TextProcessor, исправлены в том же коммите что и live-форматирование.

### Баг 1: «удалить» удаляет предложение вместо слова

**Проблема**: «удалить» срабатывала в ЛЮБОМ месте текста. Если пользователь говорил «я хочу удалить файл», слово «удалить» воспринималось как команда и удаляло «хочу».

**Фикс**: команда «удалить» срабатывает ТОЛЬКО если после неё нет обычных слов (только другие команды или конец текста). Метод `is_tail_commands_only()` проверяет что все оставшиеся токены — команды.

```rust
if action == Action::DeleteLastWord && !self.is_tail_commands_only(&tokens, i + len) {
    // Не команда — обрабатываем как обычное слово
}
```

### Баг 2: «точка с запятой» не распознаётся

**Проблема**: ASR может выдавать «точка,» (с пунктуацией), и `normalize("точка,")` ≠ `"точка"`. Команда из 3 слов не матчится.

**Фикс**: в `match_command` токены сравниваются через `strip_punct()`, убирающую пунктуацию:

```rust
tokens[i..i + len]
    .iter()
    .map(|t| strip_punct(&normalize(t)))
    .eq(cmd.words.iter().cloned())
```

### Баг 3: «+792344-пять 55» вместо «+792344555»

**Проблема**: «дефис» или «тире» между числами воспринималось как команда пунктуации и разрывало числовой прогон.

**Фикс**: проверка «плюс/минус/дефис/тире» между числами перемещена ПЕРЕД `match_command`. Теперь «тире» между числами → «-» (не разрывает прогон), а «тире» вне числового контекста → «—» (команда).

## Связанные wiki-страницы

- [[ui_components]] — обзор всех компонентов
- [[context_menu]] — InputActions меню (Send/Clear)
- [[device_cheatsheet]] — STT (sherpa-onnx) на Anbernic
- [[voice_text_postprocessing]] — детали постобработки (команды, числа, аббревиатуры)
