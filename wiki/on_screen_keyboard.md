---
title: On-Screen Keyboard
tags: [ui, keyboard, input, anbernic]
related: [[project_selector_ui]], [[ui_components]]
---

# On-Screen Keyboard

> Полноэкранный ввод пути для добавления проекта. Компонент OskState + экран KeyboardInput.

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

**EN (после переключения с RU):**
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

## Связанные wiki-страницы

- [[project_selector_ui]] — экран выбора проекта, навигация, авто-обнаружение
- [[ui_components]] — переиспользуемые компоненты UI (HintBar, CursorList, OskState)
- [[pi_rpc_protocol]] — валидация пути через dispatcher

## Edit Text — редактирование надиктованного сообщения (2026-09-03)

Экран ввода (NewSession / follow-up в SessionView) не позволял править надиктованный STT текст. Решение: пункт **Edit** в меню InputActions (Send/Clear/**Edit**).

**Механика** (`app.rs`):
- `osk_edit_target: Option<InputMenuTarget>` (NewSession/FollowUp) — признак «OSK правит сообщение, а не путь».
- `osk_stashed_voice_input: Option<VoiceInput>` — VoiceInput со своим STT-движком прячется на время редактирования; при возврате движок жив (без перезагрузки модели 45с), `text_buffer` получает отредактированный текст.
- `begin_osk_edit(text)`: osk_state.clear() → посимвольный `insert_at_cursor` → `toggle_mode()` (сразу режим InputEdit, курсор в конце текста) → `Mode::KeyboardInput`.
- `cancel_osk_edit()`: B на клавиатуре — текст возвращается в голосовой экран (text_buffer + буфер), режим прежний.
- **Send из edit-режима**: `osk_editing_text(target)` читает `osk_state.text()`; stash убивается; отправка штатная (start_session / send_message_smart / steer-развилка).
- **Clear из edit-режима**: чистит osk текст + stash text_buffer (остаёмся на клавиатуре).
- Item «Edit» скрыт, когда уже находимся в OSK-редактировании (меню из OSK = Send/Clear).
- Steer/FollowUp развилка: pending_text берётся из osk-текста; Cancel → `cancel_osk_edit()`, Selected → stash cleanup.

**Отрисовка** (`draw_keyboard_input`): заголовок «Edit Text · Lang · Mode» (вместо «Add Project»); в edit-режиме сообщения шрифт 1x (не 3x как у пути) → строка ~29px; поле минимум **3 строки** (`visible_vlines.max(3)`), динамика до MAX_VISIBLE_LINES=5. Placeholder «(edit with keyboard below)».

**Управление**: X/Submit — меню (Send/Clear); R1 — grid↔edit; Y — DEL; B — отмена редактирования (возврат на голосовой экран); A — вставка символа (long-press — uppercase).

### Фикс позиции курсора в edit-режиме (2026-09-05)

**Проблема**: курсор рисовался со смещением от символов, на которые реально воздействовал. При удалении (Y) символы удалялись в одном месте, а курсор visually стоял на несколько позиций левее/правее.

**Корень**: `approx_char_w = font_size_input` — предполагалось, что ширина глифа = размеру шрифта в пикселях. Но `font_size_input` — это высота шрифта, а не ширина глифа. Для F77MinecraftRegular (pixel font) ширина глифа при заданном размере не равна `font_size`.

**Фикс**: измеряем реальную ширину глифа через `ctx.fonts(|f| f.layout_job(...).size().x)` для символа "M" тем же `FontId::proportional(font_size_input)`. Измеренное значение используется и для `chars_per_line`, и для позиции курсора — так визуальная и логическая позиции всегда совпадают.

