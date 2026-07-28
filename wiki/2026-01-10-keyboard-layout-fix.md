# 2026-01-10: Keyboard Layout Fix

## Проблема

На экране ввода пути клавиатура имела асимметричный gap - справа больше, чем слева. После первичного исправления (8851f9c) проблема частично решилась, но осталась.

## Причина

Проблема была вызвана **двойным резервированием пространства** в коде рендеринга ячеек:

```rust
// Было (проблемный код)
cell_frame.show(ui, |ui| {
    ui.set_min_size(egui::vec2(cw, ch_size));  // Первый раз
    
    // ... формирование текста ...
    
    ui.allocate_exact_size(  // Второй раз - конфликт!
        egui::vec2(cw, ch_size),
        egui::Sense::hover(),
    );
});
```

Двойной вызов приводил к неконсистентному поведению egui layout engine.

## Решение

Заменил двойное резервирование на установку точных размеров + центрированный layout:

```rust
// Стало (исправленный код)
cell_frame.show(ui, |ui| {
    ui.set_width(cell_w);   // Точная ширина
    ui.set_height(cell_h);  // Точная высота
    
    // ... формирование текста ...
    
    // Центрированный layout вместо ручного резервирования
    ui.with_layout(
        egui::Layout::centered_and_justified(egui::Direction::TopDown),
        |ui| {
            ui.label(
                egui::RichText::new(&display_label)
                    .color(text_col)
                    .font(egui::FontId::proportional(font_size))
            );
        }
    );
});
```

## Результат

- **Коммит**: `73693c3 fix(ui): eliminate keyboard cell gap by removing double allocation`
- Все 28 тестов прошли
- Клавиатура теперь симметрична - нет видимого gap справа

## Ключевые уроки

1. **Не использовать двойное резервирование** в egui - это приводит к конфликтам layout engine
2. **Устанавливать точные размеры** через `set_width`/`set_height` вместо `set_min_size` когда нужна предсказуемая ширина
3. **Использовать `with_layout`** для позиционирования вместо ручного `allocate_exact_size` где это возможно

## Файлы

- `stt-comparator/src/app.rs` - исправление в `draw_keyboard_input`
