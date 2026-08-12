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
