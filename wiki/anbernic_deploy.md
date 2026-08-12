---
title: Anbernic Deploy
tags: [device, deploy, anbernic]
related: [[device_cheatsheet]], [[system_startup]]
---

# Деплой на устройство

> Подробное руководство по деплою PI Link на Anbernic. Быстрый референс: [[device_cheatsheet]].

## По WiFi (предпочтительно)

> **Используйте алиас `pi-deploy`** — он делает всё сразу (build + scp во все 6 локаций + IP update + relay restart).

Ручной деплой:
```bash
MAC_IP=$(ipconfig getifaddr en0)
REMOTE=root@192.168.1.209
SSH_OPTS="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic"

# Бэкап текущего бинаря
ssh $SSH_OPTS $REMOTE "cp /roms/ports/pilink/pi-link.aarch64 /roms/ports/pilink/pi-link.aarch64.bak"

# Залить бинарь + порт-файлы
scp $SSH_OPTS stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    $REMOTE:/roms/ports/pilink/pi-link.aarch64
scp $SSH_OPTS stt-comparator/port/PI-Link.sh $REMOTE:/roms/ports/PI-Link.sh
scp $SSH_OPTS stt-comparator/port/pilink.gptk $REMOTE:/roms/ports/pilink/

# Обновить IP + cover.png + перезапуск ES
ssh $SSH_OPTS $REMOTE "
OLD=\$(grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
sed -i \"s/\$OLD/$MAC_IP/\" /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
chmod +x /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
systemctl restart essway  # сервис называется essway (EmulationStation-with-Sway)
"
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh после scp!**

## По USB (если WiFi недоступен)

Подключить Anbernic по USB, подключить CDC-NCM:

```bash
SSH_OPTS="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic"
scp $SSH_OPTS stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@fe80::2%en13:/roms/ports/pilink/pi-link.aarch64
# Или по IPv4: root@192.168.44.2
```

⚠️ **Не забыть `chmod +x` на PI-Link.sh после scp!**

## Структура файлов на устройстве

⚠️ **Все 6 "копий" PI-Link.sh — это hardlinks на 2 реальных файла. Обновлять нужно только 2!**

Проверено (inode analysis, 2026-08-07):
- `/roms` → **симлинк** на `/storage/roms` (`lrwxrwxrwx /roms -> /storage/roms`)
- Все 3 корневых `PI-Link.sh` — hardlinks (inode 851985):
  - `/roms/ports/PI-Link.sh` (через symlink → /storage/roms)
  - `/storage/roms/ports/PI-Link.sh` ← **реальный файл #1**
  - `/storage/games-internal/roms/ports/PI-Link.sh` (hardlink)
- Все 3 `pilink/PI-Link.sh` — hardlinks (inode 75453):
  - `/roms/ports/pilink/PI-Link.sh` (через symlink → /storage/roms)
  - `/storage/roms/ports/pilink/PI-Link.sh` ← **реальный файл #2**
  - `/storage/games-internal/roms/ports/pilink/PI-Link.sh` (hardlink)

`cp` перезаписывает через существующий inode (truncate+write), поэтому все hardlinks остаются синхронизированы. **Достаточно обновить только 2 уникальных файла** — остальные обновятся автоматически.

ES recovery XML (`/storage/.config/emulationstation/recovery/ports/PI-Link.xml`):
```xml
<path>./PI-Link.sh</path>  ← резолвится в /roms/ports/PI-Link.sh → /storage/roms/ports/PI-Link.sh
```

**Реально обновлять нужно только 2 файла** (остальные — hardlinks):
```
/storage/roms/ports/PI-Link.sh          ← ЗАПУСКАЕТСЯ ES! (inode 851985)
/storage/roms/ports/pilink/PI-Link.sh   ← подпапка (inode 75453)
```

Бинарь и ресурсы (только в подпапке pilink/):
```
/roms/ports/pilink/
├── pi-link.aarch64      ← основной бинарь
├── pi-link.aarch64.bak  ← бэкап прошлой версии
├── pilink.gptk          ← маппинг геймпада → клавиши
├── port.json            ← метаданные PortMaster
├── cover.png            ← обложка для EmulationStation (ES показывает именно её!)
├── screenshot.png       ← скриншот (должен = cover.png, ES игнорирует screenshot)
├── gameinfo.xml         ← описание (image: ./pilink/cover.png)
├── README.md            ← описание порта
└── log.txt              ← последний лог запуска
```

⚠️ **ES показывает `cover.png`, а не `screenshot.png`!** После обновления `screenshot.png` нужно:
```bash
cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
systemctl restart essway  # сервис называется essway (EmulationStation-with-Sway)
```

## Связанные wiki-страницы

- [[device_cheatsheet]] — быстрый референс: SSH, IP, пути, кнопки
- [[system_startup]] — запуск dispatcher relay, алиасы, деплой-команды
- [[../anbernic_setup.md]] — полный raw source по устройству
