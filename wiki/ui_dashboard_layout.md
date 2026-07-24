---
title: UI Dashboard Layout
tags: [ui, dashboard, layout, hint-bar]
related: [[model_selector_ui]], [[pi_link_architecture]]
---

# UI Dashboard Layout

> Коммиты `83760bc`, `06e1d62` (2026-07-23 — 2026-07-24). Правки по фидбеку пользователя.

## Структура Dashboard (сверху вниз)

```
┌─────────────────────────────────────────────────────┐
│  ● openrouter/qwen/qwen3.7-plus    15k/1000k 0.02$ │ ← Header (connection + model + tokens)
├─────────────────────────────────────────────────────┤
│  Last Session                                        │ ← Full-width card (если есть)
│  "What is the capital of France?"                    │
│  ● Done                                              │
├─────────────────────────────────────────────────────┤
│  [+]                                                 │ ← Small square button (72×72px)
│                                                      │
└──────────────────────────────────────────────────────┘
  ⇅: Navigate   A: Select   B: Exit                   ← Hint bar (pinned bottom)
```

## Ключевые правки

### 1. Hint bar — pinned к нижнему краю

**Проблема:** Hint bar рендерился сразу под последней кнопкой (если контент маленький — сразу под [+]).

**Решение:** Использовать `add_space()` вместо `allocate_ui()` для резервирования места:
```rust
// Контент (header, card, button)
self.draw_header(...);
if has_session { self.draw_last_session_card(...); }
self.draw_new_session_button(...);

// Двигаем hint bar к низу
let remaining = ui.available_height() - (HINT_BAR_H + HINT_MARGIN);
if remaining > 0.0 {
    ui.add_space(remaining);
}

self.draw_hint_bar(ui);
```

**Размеры:**
- `HINT_BAR_H = 44.0` (высота)
- `HINT_MARGIN = 8.0` (margin сверху)

### 2. Кнопка [+] — центрирование

**Проблема:** Плюс не был в центре из-за `inner_margin(6.0)`.

**Решение:** Использовать `painter().text()` с `Align2::CENTER_CENTER`:
```rust
ns_frame.show(ui, |ui| {
    let (rect, _) = ui.allocate_exact_size(vec2(btn_size, btn_size), Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "+",
        FontId::proportional(FONT_HUGE),
        WHITE,
    );
});
```

### 3. Модель/Token — показ после handshake

**Проблема:** Placeholder `anthropic/claude-sonnet-4` показывался до получения реальных данных от PI daemon.

**Решение:** Сменить `current_model: Model` → `current_model: Option<Model>`:
```rust
pub fn current_model(&self) -> Option<&Model> {
    self.current_model.as_ref()
}

// Dashboard: если None → показывать "…"
let model_text = rpc.current_model()
    .map(|m| m.display_name())
    .unwrap_or_else(|| "…".to_string());
```

**Handshake при коннекте:**
```rust
send_raw(r#"{"type":"get_state"}"#);
send_raw(r#"{"type":"get_available_models"}"#);
```

### 4. Hint bar — крупнее (в 3×)

**Было:** `FONT_MICRO = 11px`
**Стало:** `FONT_HINT = 24px`

### 5. Last session card — full width

**Проблема:** Card сжимался до размера текста.

**Решение:** `ui.set_min_width(ui.available_width().max(0.0))`

## Файлы

- `stt-comparator/src/dashboard.rs` — `Dashboard::draw()`, hint bar, button
- `stt-comparator/src/app.rs` — `draw_model_selector()`, text fallback
- `stt-comparator/src/theme.rs` — `FONT_HINT = 24.0`

## Text fallback на Mac

Если STT (sherpa-onnx) недоступен → VoiceInput показывает `TextEdit` поле:
```rust
let use_voice = self.voice_is_usable(); // false если Loading > 5s или Failed

if !use_voice {
    // Показать текстовое поле вместо VoiceInput
    egui::TextEdit::multiline(text)
        .hint_text("Type your prompt here…")
        .show(ui);
}
```

## Коммиты

- `83760bc` — Dashboard sizing + ModelSelector cursor nav + bigger hints
- `06e1d62` — Pin hint bar to bottom edge + center button + real model init
