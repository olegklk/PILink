---
title: Sounds & haptics
tags: [ui, feedback, sound, haptics]
related: [ui_components]
---

# Sounds & haptics

Модуль `stt-comparator/src/sounds.rs` — единое место для всех звуков и
тактильных фидбеков приложения (растёт со временем).

## Победа агента (`play_victory`)

Когда агент **доходит до финального решения** (событие `agent_settled`,
статус сессии `Done`), срабатывает `sounds::play_victory()`:

1. **Звук** — встроенный `assets/victory.wav` (мажорный арпеджио
   C5-E5-G5-C6, ~0.6 c), вшит в бинарник через `include_bytes!`,
   пишется во временный файл и проигрывается системным плеером:
   - **Mac** — `afplay`;
   - **Anbernic** — `aplay -q` (или `paplay`, если нет ALSA).

   > **Self-heal (2026-08-13):** перед проигрыванием на Anbernic модуль
   > вызывает `wpctl set-mute @DEFAULT_AUDIO_SINK@ 0` (через один
   > `sh -c`, fire-and-forget). Причина: PipeWire-синк может оказаться
   > в состоянии MUTED (горячая клавиша громкости / quick menu) —
   > тогда вибрация работает, а звука нет.
2. **Хаптика** — вибрационный мотор Anbernic через **evdev FF_RUMBLE**
   (см. ниже). На Mac хаптики нет (Taptic Engine Mac не используется —
   тактильный фидбек живёт только на handheld).

Все вызовы — fire-and-forget (не блокируют поток RPC). Debounce ≥ 2 с,
чтобы `agent_end` сразу после `agent_settled` не дублировал звонок.

## Хаптика на Anbernic: evdev force feedback

RG35XX Pro (Allwinner H700) **имеет вибрационный мотор**. В Rocknix он
включён через joypad-драйвер:

- dts (патч `0150-add-forcefeedback.patch`): нода `rocknix-singleadc-joypad`,
  `pwms = <&pwm 2 1000000 0>` — PWM2 на пине PH2;
- драйвер создаёт evdev-устройство **"H700 Gamepad"** (vendor `0x484B`,
  product `0x14DF`) с поддержкой FF_RUMBLE;
- ядро H700: `CONFIG_INPUT_FF_MEMLESS=y`.

Доступ — стандартный Linux API (тот же, что у RetroArch):

1. `EVIOCSFF` — загрузить эффект `FF_RUMBLE` (strong/weak magnitude);
2. `write(EV_FF, id, 1)` — запустить;
3. пауза;
4. `write(EV_FF, id, 0)` — остановить; `EVIOCRMFF` — удалить эффект.

Поиск устройства: скан `/dev/input/event0..31`, приоритет по
vendor/product `0x484B:0x14DF`, fallback — имя содержит "Gamepad".
Нужен fd с write-доступом (`O_RDWR`).

> ⚠️ Sysfs-PWM путь (как у RG353P: `DEVICE_PWM_MOTOR="pwmchip1"`) здесь
> **не работает**: PWM2 занят драйвером joypad, экспорт в `/sys/class/pwm`
> вернёт EBUSY.

## Диагностика: «вибрация есть, звука нет»

Симптом: хаптика срабатывает (evdev FF_RUMBLE), а звука не слышно.

Первая проверка — состояние PipeWire-синка на устройстве:

```bash
# на Anbernic:
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir
wpctl status   # → Sinks: Built-in Audio Internal Speaker [vol: 0.75 MUTED]
```

**Причина (проверено 2026-08-13):** синк `Built-in Audio Internal
Speaker` находился в **MUTED**. ALSA-уровень при этом в норме
(`amixer -c 0`: Speaker Playback [on], Line Out 97%) — mute жил только
в PipeWire-сессии Wireplumber и нигде не персистился (нет файлов
в `/var/lib/wireplumber`, нет настроек в `es_settings.cfg`).
Значит источник — транзиентный: горячая клавиша громкости / quick
menu / случайный тогл.

Лечение:
```bash
wpctl set-mute @DEFAULT_AUDIO_SINK@ 0   # или wpctl set-mute 55 0
```
Проверка после: `wpctl status` → синк без MUTED, тест
`aplay -q /tmp/pilink-victory.wav` → exit 0, в wpctl виден активный
поток `output_FL/FR → CDC PCM Codec-0`.

Со сборки 2026-08-13 приложение само размучивает синк перед проигрыванием
(см. выше), так что сбой этой природы больше не повторится.

## Победа на Mac — только звук

`platform::current() == Mac` → хаптика пропускается. При тестировании
легенды на Mac можно проверить только звук.

## Связанные страницы

- [[session]] — событие `handle_agent_settled` (точка вызова)
- [[platform]] — платформенный guard
- [[device_cheatsheet]] — сборка/деплой на Anbernic
