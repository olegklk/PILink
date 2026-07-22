# Task 01: Тест навигации с геймпада

**Проект:** PI Link — полноэкранное Rust+egui приложение на Anbernic RG35XX Pro для голосового взаимодействия с PI агентом.  
**Ветка:** `develop` (git `9524c0d`)  
**Зависимости от задач:** Task 04 (draft persist) — не блокирует; Task 05 (real RPC) — не блокирует

---

## Что нужно сделать

Проверить и убедиться, что навигация с геймпада (d-pad + analog sticks) работает корректно на самом устройстве. Текущий скриншот показывает что Dashboard рендерится (model name жёлтый, кнопка «+» видна), но реальное нажатие кнопок с геймпада ещё не тестировано.

### Шаги

1. Собрать и залить актуальный бинарь на устройство:
   ```bash
   cd ~/Projects/PIAssistent/stt-comparator
   cargo zigbuild --release --target aarch64-unknown-linux-gnu
   ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 'pkill -9 pi-link'
   scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
     target/aarch64-unknown-linux-gnu/release/pi-link \
     root@192.168.1.209:/storage/roms/ports/pilink/pi-link.aarch64
   ```
2. Запустить из ES: Ports → PI Link → A
3. Проверить:
   - **d-pad Down** → фокус переходит с «model name» на «+» (крестик подсвечивается жёлтым)
   - **d-pad Up** → фокус возвращается на «model name»
   - **Analog stick Up/Down** → то же что d-pad
   - **A** на «+» → открывается режим NewSession
   - **A** на «model name» → открывается ModelSelector
   - **B** из любого под-режима → возврат в Dashboard
   - **B** из Dashboard → выход из приложения

### Возможные проблемы и что проверить

| Проблема | Причина | Fix |
|---|---|---|
| Кнопки не реагируют | gptokeyb не запущен / порт не в `ports/` | Проверить `/storage/roms/ports/PI-Link.sh` |
| Фокус не двигается | Key event не доходит до app.rs | Проверить в логе `adb logcat` или `/tmp/app.log` |
| Analog stick не работает | gptk маппинг missing | `port/pilink.gptk` содержит `left_analog_up = up` |
| Warmup съедает нажатие | Первые 3 сек игнорируются | Ждать 3 сек после старта |

### Ключевые места в коде

- **app.rs** `handle_keys()` — dispatch по Mode; строки `match &self.mode`, `Mode::Dashboard`
- **dashboard.rs** `focus_up()`, `focus_down()` — навигация между секциями
- **theme.rs** `ACCENT_YELLOW` — цвет фокуса
- **port/pilink.gptk** — маппинг кнопок геймпада → клавиши
- **port/PI-Link.sh** — launch-скрипт: gptokeyb, swaymsg focus

### Устройство

- **IP:** `192.168.1.209` (WiFi)
- **SSH:** `ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209`
- **Port files:** `/storage/roms/ports/PI-Link.sh` + `/storage/roms/ports/pilink/`
- **Log:** `/tmp/app.log` (перезаписывается при каждом запуске)

### Acceptance criteria

- ✅ d-pad Up/Down переключает фокус между секциями Dashboard (model name ↔ +)
- ✅ Analog sticks работают как d-pad
- ✅ A на секции открывает соответствующий режим
- ✅ B из любого под-режима возвращает в Dashboard
- ✅ B из Dashboard закрывает приложение

---

## Связь с проектом

Это тест-задача: вся логика уже реализована в предыдущих коммитах. Она проверяет что геймпад → gptokeyb → egui key events → app.rs dispatch → mode transitions работают end-to-end на устройстве. Без этого теста последующие задачи (02, 03) тоже не могут быть проверены.
