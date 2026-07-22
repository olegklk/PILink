# Task 04: Persist draft (черновики в файл)

**Проект:** PI Link — голосовое приложение для Anbernic RG35XX Pro  
**Ветка:** `develop`  
**Зависимости:** Task 02 (NewSession работает) — черновик сейчас в памяти, нужно в файл

---

## Что нужно сделать

Сохранять черновик NewSession (текст голосового ввода при B-exit с подтверждением) в файл на устройстве и восстанавливать его при следующем входе в NewSession. Сейчас `draft: Option<String>` в `App struct` (app.rs) — в памяти, теряется при перезапуске приложения.

### Требования

1. **Сохранение:** при Dialog::ExitSaveDraft → да → записать текст в `/storage/roms/ports/pilink/draft.txt`
2. **Загрузка:** при входе в NewSession — если `draft.txt` существует — передать его содержимое в `VoiceInput::new_with_text()`
3. **Удаление:** после успешной отправки запроса (X=send) — удалить `draft.txt`
4. **Кодировка:** UTF-8, без BOM
5. **Обработка ошибок:** если файл не читается — промолчать и начать с пустым полем

### Изменения в коде

#### app.rs — App struct
```rust
// Добавить поле
use std::path::PathBuf;
const DRAFT_PATH: &str = "/storage/roms/ports/pilink/draft.txt";

struct App {
    // ... existing fields
    draft: Option<String>,  // уже есть, но нужно добавить загрузку из файла
}
```

#### app.rs — App::new()
```rust
// В fn new() после инициализации:
let draft = std::fs::read_to_string(DRAFT_PATH).ok();
Self {
    // ... other fields
    draft,
}
```

#### app.rs — Dialog::ExitSaveDraft handling
```rust
// При "yes" (сохранить):
if yes {
    if let Some(text) = current_text {
        let _ = std::fs::write(DRAFT_PATH, &text);
        self.draft = Some(text); // кэш в памяти тоже
    }
    // kill server, exit to dashboard
}
```

#### app.rs — submit (X=send) в NewSession
```rust
// После rpc.start_session(&prompt):
let _ = std::fs::remove_file(DRAFT_PATH);
self.draft = None;
```

#### app.rs — вход в NewSession
```rust
// При активации «+» в Dashboard:
let text = self.draft.take().unwrap_or_default();
self.new_session_input = Some(VoiceInput::new_with_text(&text));
```

### Где хранить

`/storage/roms/ports/pilink/draft.txt` — рядом с бинарником, персистентно на SD-карте.

### Формат файла

Просто текст UTF-8, одна строка (переводы строк из распознавания тоже сохраняются). Без метаданных, без JSON — просто текст.

### Acceptance criteria

- ✅ Записать текст, B → "Сохранить?" → A → файл создан в `/storage/roms/ports/pilink/draft.txt`
- ✅ Запустить приложение заново → A на «+» → текст восстанавливается в поле
- ✅ Отправить текст (X=send) → файл удалён → следующий вход в NewSession с пустым полем
- ✅ B → "Сохранить?" → B → файл НЕ создан (текст отброшен)
- ✅ Файл переживает перезапуск приложения (не reboot — просто kill + restart)
- ✅ На MacOS (локальная сборка) — не падает если файла нет (read_to_string().ok())

### Связь с проектом

Draft persist — улучшение UX: пользователь может начать формулировать запрос, передумать и уйти в Dashboard, затем вернуться и продолжить. Без этого каждый B-exit терял весь введённый голосом текст. После реализации можно будет также сделать «просмотр черновика» как пункт Dashboard (опционально).
