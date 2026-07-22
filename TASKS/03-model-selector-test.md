# Task 03: Тест ModelSelector

**Проект:** PI Link — голосовое приложение для Anbernic RG35XX Pro  
**Ветка:** `develop`  
**Зависимости:** Task 01 (геймпад навигация работает)

---

## Что нужно сделать

Проверить полноэкранный режим выбора модели: список моделей прокручивается, текущая подсвечена "->" + жёлтым, A — выбирает новую модель, B — возврат в Dashboard, выбранная модель отображается в шапке Dashboard.

### Сценарии проверки

#### Сценарий A: Открытие и навигация
1. Dashboard → d-pad Down на «model name» → A → ModelSelector
2. Список моделей выровнен по левому краю с отступом 4 пробела
3. Текущая модель (по умолчанию `anthropic/claude-sonnet-4`) отмечена слева «->» и жёлтым цветом
4. d-pad Down → курсор переходит на следующую модель (не «->» подсвечивается)
5. d-pad Up → обратно

#### Сценарий B: Выбор модели
1. Перейти курсором на `openai/gpt-4o`
2. A → ModelSelector закрывается
3. В Dashboard шапка показывает `openai/gpt-4o` (жёлтым, в фокусе)
4. Вернуться к списку → `openai/gpt-4o` помечена "->"

#### Сценарий C: Выход без выбора
1. A на model name в Dashboard → ModelSelector
2. B → возврат в Dashboard, модель не изменилась

### Текущий список моделей (session.rs, ~строка 85)

```rust
Model::new("anthropic", "claude-sonnet-4"),   // default
Model::new("anthropic", "claude-haiku-3.5"),
Model::new("anthropic", "claude-opus-4"),
Model::new("openai", "gpt-4o"),
Model::new("openai", "gpt-4o-mini"),
Model::new("openai", "o3-mini"),
Model::new("google", "gemini-2.5-pro"),
Model::new("google", "gemini-2.5-flash"),
Model::new("meta", "llama-3.3-70b"),
Model::new("xai", "grok-2"),
```

После выбора модели `token_usage` сбрасывается.

### Ключевые места в коде

- **app.rs** — `Mode::ModelSelector { selected: usize }`, курсор в `self.model_cursor`
- **app.rs `draw_model_selector()`** — render списка со ScrollArea, «->» маркер, жёлтый для current
- **dashboard.rs** — model name в шапке, цвет меняется при фокусе
- **session.rs** — `set_model(model)` меняет `current_model`, сбрасывает `token_usage`

### Возможные проблемы

- **ScrollArea:** список из 10 моделей должен уместиться на 480px без скролла, но если модели добавятся — скролл должен работать
- **Модель не отображается в шапке:** проверить `rpc.current_model().display_name()` в dashboard.rs render
- **Token usage не сбрасывается:** проверить `set_model()` в session.rs

### Связь с проектом

ModelSelector — одна из трёх интерактивных секций Dashboard. Пользователь должен иметь возможность менять LLM без перезапуска приложения. После подключения реального RPC (Task 05) список моделей будет приходить от PI daemon, а не быть захардкоженным. Сейчас это UI-плейсхолдер.
