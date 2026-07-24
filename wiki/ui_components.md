---
title: UI Components (reusable)
tags: [ui, components, refactor]
related: [[ui_dashboard_layout]], [[model_selector_ui]]
---

# Переиспользуемые UI-компоненты

> Коммит `a146443` (2026-07-24). Рефакторинг: извлечение переиспользуемых
> модулей из inline-кода в `app.rs` / `dashboard.rs`.

## Компоненты

| Файл | Компонент | Назначение |
|---|---|---|
| `hint_bar.rs` | `HintBar`, `HintButton` | Прижатый книзу bar с подсказками кнопок. Принимает массив кнопок, рисует `[A] Label [B] Back`. Всегда полная ширина, фиксированная высота. |
| `cursor_list.rs` | `CursorList<T>` | Generic scrollable список с wrap-around курсором. Принимает closure для рендера строки. Базовый кирпич для ModelSelector и любых других списков с клавиатурной навигацией. |
| `model_selector.rs` | `ModelSelector` | Построен на `CursorList<Model>`. Рисует список моделей со статусами (★ selected, → cursor, ▶ both). Возвращает `ModelSelectorAction` (None, Select, Cancel). |
| `screen_header.rs` | `ScreenHeader`, `ConnectionDot`, `PulsingDot` | Общий header для всех экранов. Слева — title, справа — connection dot + optional trailing (tokens, status). `ConnectionDot` отображает цвет/глиф по `RpcState`. `PulsingDot` — анимированный пульс для live-индикаторов. |

## Модель состояния подключения

`session.rs` добавлен enum `ModelAvailability<'_>`:

```rust
pub enum ModelAvailability<'a> {
    Connecting { elapsed_secs: f32 },     // handshake в процессе (< 10с)
    RelayUnavailable { elapsed_secs: f32 }, // таймаут 10с, PI не отвечает
    Available(&'a [Model]),                // ответ получен
}
```

`PiRpcClient` трекает:
- `first_poll_at: Option<Instant>` — время первого poll()
- `models_handshake_done: bool` — флаг прихода `get_available_models`

Метод `pub fn model_availability(&self) -> ModelAvailability<'_>` — точка
интеграции с UI. Таймаут: `MODEL_HANDSHAKE_TIMEOUT_SECS = 10.0`.

## Контракт использования

```rust
// В каждом режиме:
egui::CentralPanel::default().show(ctx, |ui| {
    // 1. Header (всегда)
    ScreenHeader::new("Title")
        .trailing_text("trailing", WHITE)   // опционально
        .draw(ui, rpc);
    ui.add_space(6.0);

    // 2. Content (reserving HINT_BAR_RESERVED снизу)
    let content_h = ui.available_height() - HINT_BAR_RESERVED;
    ui.allocate_ui(vec2(w, content_h), |ui| { /* main content */ });

    // 3. HintBar (всегда)
    HintBar::show_from_slice(ui, &HINT_NAVIGATE);
});
```

## Что ещё можно декомпозировать

- `VoiceInput.draw` — имеет inline `metrics_h`, `text_h = avail - 40 - 4`.
  Может использовать константы `VOICE_METRICS_H`, `VOICE_TEXT_MIN_H`.
  ✅ Уже вынесено в theme.rs (VOICE_METRICS_H = 40, VOICE_TEXT_MIN_H = 120).
- Pulse-логика в `dashboard.rs::draw_last_session_card` дублируется.
  Кандидат на `PulsingDot::show()`.
- `SessionView` header — сейчас inline, можно завернуть в ScreenHeader.
- NewSession "✎ Text Input" — инлайн. Кандидат на ScreenHeader.

## Метрики

- Новые компоненты: **3** файла (cursor_list, model_selector, screen_header)
- Удалено magic-constants из app.rs: **~30** значений
- Сокращение inline-кода в draw-методах: **~200 строк** в app.rs
