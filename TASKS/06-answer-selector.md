# Task 06: AnswerSelector (режим ответов на вопросы PI) — РЕАЛИЗОВАНО 2026-09-09

> Отклонения от исходного спека: sentinel-ряд = «Type something.» расширения ask_user_question (не «Свой ответ...»);
> B на mandatory → warning «Choose an answer», второе B = cancel диалога (аварийный выход); свободный ответ = голос + OSK-Edit (InputMenuTarget::Answer).
> Детали и рендер — [[../wiki/answer_selector_ui]].

**Проект:** PI Link — голосовое приложение для Anbernic RG35XX Pro  
**Ветка:** `develop`  
**Зависимости:** Task 05 (реальный RPC с UserInputRequired событием)

---

## Что нужно сделать

Добавить полноэкранный режим `AnswerSelector` для ответов на вопросы от PI agent. Когда PI в процессе сессии задаёт вопрос пользователю с вариантами ответов, приложение переходит в этот режим:

- Список вариантов ответов
- Навигация d-pad/стик Up/Down
- A — выбрать вариант
- B — предупреждение «Выберите ответ» (нельзя выйти без выбора)
- Если выбран "свой ответ" (специальный пункт списка) — встроенный VoiceInput для голосового ввода

### Дизайн режима

```
─────────────────────────────────────────┐
│  Какой вариант предпочитаете?           │ ← вопрос PI
├─────────────────────────────────────────┤
│  Вариант первый                         │ ← навигация Up/Down
│  -> Вариант второй                      │ ← фокус жёлтым
│     Вариант третий                      │
│     Свой ответ...                       │
├─────────────────────────────────────────┤
│         :Navigate  A:Select  B:Back    │ ← B показывает warning
└─────────────────────────────────────────┘
```

### Поведение

1. **Обычный выбор:** A на варианте → отправить текст варианта как ответ → возврат в SessionView
2. **"Свой ответ":** A на "Свой ответ..." → VoiceInput внутри AnswerSelector
   - Пользователь говорит → текст в буфере
   - A → отправить как ответ → возврат в SessionView
   - B → предупреждение "Выберите ответ" (диалог, нельзя закрыть без выбора)
3. **B на списке:** warning dialog «Выберите ответ» → A = закрыть warning (фокус остаётся), B = закрыть warning
4. **Навигация:** d-pad Up/Down или analog sticks, циклически или с ограничением

### Изменения в коде

#### app.rs — новый Mode variant
```rust
pub enum Mode {
    // ... existing
    AnswerSelector {
        question: String,
        options: Vec<String>,
        selected: usize,
        voice_input: Option<VoiceInput>,  // None пока не выбран "свой ответ"
    },
}
```

#### app.rs — handle_keys для AnswerSelector
```rust
Mode::AnswerSelector { selected, voice_input, .. } => {
    if let Some(ref mut vi) = voice_input {
        // Режим голосового ввода для "своего ответа"
        vi.update_engine();
        if toggle { vi.toggle(); }
        if submit { /* отправить ви.text_buffer */ }
        // B в voice mode → warning
    } else {
        // Список вариантов
        if up { *selected = selected.checked_sub(1).unwrap_or(options.len()-1); }
        if down { *selected = (*selected + 1) % options.len(); }
        if toggle {
            if options[*selected] == "Свой ответ..." {
                // Перейти в voice mode
                *voice_input = Some(VoiceInput::new());
            } else {
                // Отправить выбранный вариант
                let answer = options[*selected].clone();
                rpc.send_message(&answer);  // или send_reply()
                self.mode = Mode::SessionView;
            }
        }
        if back {
            self.dialog = Dialog::MustChooseAnswer;
        }
    }
}
```

#### app.rs — новый Dialog variant
```rust
enum Dialog {
    // ... existing
    MustChooseAnswer,  // warning: нельзя выйти без выбора
}
```

#### session.rs — новое событие
```rust
// В PiRpcClient::poll_events() или как callback:
SessionEvent::UserInputRequired {
    question: String,
    options: Vec<String>,  // пустой = только "свой ответ"
}

// В App::update() при получении события:
if let SessionEvent::UserInputRequired { question, options } = event {
    let options = if options.is_empty() {
        vec!["Свой ответ...".to_string()]
    } else {
        options  // "Свой ответ..." добавляется автоматически если есть варианты
    };
    self.mode = Mode::AnswerSelector {
        question,
        options,
        selected: 0,
        voice_input: None,
    };
}
```

#### dashboard.rs — Session status WaitingUserInput
Уже реализован: фиолетовый фон `(168,85,247)`, статус «Waiting Input»

### VoiceInput интеграция

`VoiceInput` уже существует (voice_input.rs) и переиспользуется. В AnswerSelector:
- VoiceInput не рендерит свой header (status, hints) — только текстовую часть
- Или рендерит полный виджет поверх списка (список прячется / на фоне)

Варианты UX:
1. **Inline:** список сверху, VoiceInput текст-поле снизу при выборе "свой ответ"
2. **Fullscreen переключение:** список → (A на "свой ответ") → VoiceInput на весь экран

Рекомендуется **вариант 2** (проще, соответствует архитектуре fullscreen modes).

### Acceptance criteria

- ✅ При UserInputRequired от RPC → открывается AnswerSelector
- ✅ Список вариантов видно, d-pad навигация работает
- ✅ A на варианте → отправляется как ответ → SessionView обновляется
- ✅ A на "Свой ответ..." → VoiceInput на весь экран
- ✅ B на списке → warning "Выберите ответ" → нельзя выйти
- ✅ B в VoiceInput "свой ответ" → warning "Выберите ответ" → нельзя выйти
- ✅ Голосовой ответ отправляется → SessionView обновляется

### Связь с проектом

AnswerSelector завершает цикл взаимодействия с PI:
1. User говорит → SessionView (PI отвечает)
2. PI задаёт вопрос → AnswerSelector (user выбирает)
3. User отвечает → SessionView (PI продолжает)

Без этого режима PI не сможет вести диалог, требующий уточнений. Это финальный блок для полноценного использования PI с handheld device.
