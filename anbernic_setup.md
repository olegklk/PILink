# Anbernic RG35XX Pro (ROCKNIX) — подключение по USB к macOS

Дата: 2026-07-16 (обновлено 2026-07-23: §10 — PI RPC протокол по документации https://pi.dev/docs/latest/rpc)
Хост: MacBook Pro (macOS 26.5.2, Build 25F84)
Устройство: Anbernic RG35XX Pro, Allwinner H700, aarch64
Прошивка: ROCKNIX 20260628 nightly, branch `next`, build `1a4caf27922c0d097795de22399e041c353cce8d`
Режим USB на устройстве: **CDC-NCM** (Network Control Model), NOT RNDIS, NOT ECM.

---

## 1. Итог (как подключаться сейчас)

| Параметр | Значение |
|---|---|
| Транспорт | USB CDC-NCM gadget → macOS интерфейс **`en13`** |
| SSH хост (IPv6, работает всегда) | `fe80::2%en13` |
| SSH хост (IPv4, после настройки статики) | `192.168.44.2` |
| Логин | `root` |
| Пароль | `rocknix` |
| Ключевой вход | `~/.ssh/id_ed25519_anbernic` (без passphrase), публичный ключ в `/storage/.ssh/authorized_keys` |
| DHCP-сервер на устройстве отдаёт Mac-у | `192.168.44.1/24` |

### Команды для подключения

```bash
# Passwordless по IPv6 link-local (работает сразу после подключения кабеля):
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic -6 root@fe80::2%en13

# По IPv4 (после DHCP на Mac-е):
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.44.2
```

### Expect-хелперы (для неинтерактивного логина до настройки ключа / для скриптов)

- `/tmp/anbernic_ssh.exp "<host>" "<command>"` — авто-логин `root/rocknix` + команда. Уже настроен на использование ключа `id_ed25519_anbernic` (`IdentitiesOnly=yes`).
- `/tmp/anbernic_scp.exp <local> <remote>` — scp (на IPv6 zone пока не работал; используйте base64 через ssh для передачи файлов).
- `/tmp/anbernic_setup.sh`, `/tmp/anbernic_setup2.sh`, `/tmp/anbernic_find.sh` — диагностические скрипты.

---

## 2. Ключевые наблюдения (как дошли до результата)

### 2.1 USB-дескриптор
- macOS видит устройство как `Anbernic RG35XX Pro`, vendor `ROCKNIX`.
- `idVendor=7531 (0x1D6B)` — Linux Foundation; `idProduct=260 (0x0104)` — Multifunction Composite Gadget.
- `bDeviceClass=2` (Communication/CDC), `bNumConfigurations=1`.
- USB Serial `5fb6b5c2ed81d6a3…` кодирует MAC gadget-а: `12:b6:b5:c2:ed:81` → это же MAC у `en13` на Mac-е.

### 2.2 Два интерфейса gadget (CDC-NCM)
1. **Comm**: `bInterfaceClass=2`, `bInterfaceSubClass=13 (0x0D = NCM)`, `bInterfaceProtocol=0`, `bNumEndpoints=1` → привязан `AppleUSBNCMControl`.
2. **Data**: `bInterfaceClass=10 (0x0A = CDC Data)`, `bInterfaceSubClass=0`, `bNumEndpoints=2` → привязан `AppleUSBNCMData`, дочерний `en13` (`IOEthernetInterface`).

**Важно:** ROCKNIX использует **CDC-NCM**, а не RNDIS и не CDC-ECM. macOS 26.5.2 имеет нативный драйвер `com.apple.driver.usb.cdc.ncm` (5.0.0) и он **привязывается корректно** — `en13` это настоящий NCM-интерфейс. Проблема была не в драйвере.

### 2.3 Почему долго не поднимался link
- Изначально `en13` был `status: inactive` — carrier-а не было, потому что сторона устройства не поднимала `usb0/gadget`.
- Помогло: **перезагрузка устройства** + включение **Network** и **SSH** в ROCKNIX UI + переподключение кабеля. После этого carrier стал `active`, `media: 100baseTX <full-duplex>`.
- macOS сама выдала Mac-у link-local `169.254.170.1/16` (DHCP от устройства изначально не отвечал).

### 2.4 IPv4-обнаружение провалилось — спас IPv6
- DHCP на `en13` не получил адреса (устройство в дефолте держит `169.254.170.2/16` и НЕ запускает DHCP-сервер на usb0 в исходном конфиге... — см. ниже; на самом деле udhcpd был, но давал link-local).
- Сканирование подсетей `192.168.44/42/7`, `10.0.0`, `172.16.0`, `192.168.2/137/10/1/0` ничего не дало (ответы `192.168.0.x` были ложными — через Wi-Fi `en0`, не через `en13`).
- **Решение:** мультикаст `ping6 -I en13 ff02::1` (all-nodes) выявил соседа `fe80::2%en13` — классический short-IPv6 link-local, который g_multi/g_ether/g_ncm ставит по умолчанию. `ping6 fe80::2%en13` отвечает, TCP/22 открыт.
- SSH по `fe80::2%en13` с паролем `rocknix` — **сработал сразу**.

### 2.5 Сетевые интерфейсы устройства
```
lo: 127.0.0.1/8
gadget: <BROADCAST,MULTICAST,UP,LOWER_UP>  # USB NCM
   inet 169.254.170.2/16 (дефолт ROCKNIX) → ТЕПЕРЬ 192.168.44.2/24 (после настройки)
   inet6 fe80::2/64 (короткий link-local, удобен для SSH)
   inet6 fe80::80ba:1cff:fe92:78b1/64 (EUI-64)
wlan0: 68:8f:c9:21:72:6a (Wi-Fi, управляется NetworkManager + iwd)
```
- `HOME=/storage` (root живёт в `/storage`, не `/root`).
- `/storage/.ssh/` — место для `authorized_keys`.

### 2.6 Менеджер сети на устройстве
- **NetworkManager 1.51.4** управляет Wi-Fi (через `iwd`).
- **gadget исключён из NM**: `/etc/NetworkManager/NetworkManager.conf` содержит
  `unmanaged-devices=interface-name:gadget;interface-name:usb0;interface-name:usbnet;interface-name:rndis0`.
- gadget настраивается отдельным скриптом **`/usr/bin/usbgadget`** (запускается через udev: `/usr/lib/udev/rules.d/80-usbgadget.rules`, `SUBSYSTEMS=="extcon", ACTION=="change", RUN+="/usr/bin/usbgadget trigger"`).
- systemd-target: `usb-gadget.target` (static, активируется тегом `SYSTEMD_WANTS` на UDC через `/usr/lib/udev/rules.d/99-systemd.rules`).
- Сервиса `usbgadget.service` **нет** — управляется через udev-trigger и аргументы `start|stop|trigger|restart|cleanup` скрипта `/usr/bin/usbgadget`.

### 2.7 Конфиг статического IP на gadget
- Файл: `/storage/.cache/usbgadget/network.conf` (персистентный, в `/storage` — переживает ребут).
- Формат (source-ится скриптом):
  ```
  IP=192.168.44.2
  NETMASK=255.255.255.0
  HOSTIP=192.168.44.1
  ```
  `HOSTIP` — адрес, который `udhcpd` на устройстве выдаёт хосту (Mac-у) по DHCP.
- Логика скрипта `configure_iface()` в `/usr/bin/usbgadget`:
  - если `network.conf` не существует — генерирует его с дефолтом `IP=169.254.170.2`, `NETMASK=255.255.0.0`, `HOSTIP=<IP с последним октетом -1>`;
  - затем `ip address add ${IP}/${NETMASK} dev gadget`, `ip -6 address add fe80::2/64 dev gadget`;
  - пишет `/var/run/udhcpd.conf` (`start/end = HOSTIP`, `option msstaticroutes 0.0.0.0/32 ${IP}` — чтобы Windows считал сеть приватной);
  - стартует `/usr/sbin/udhcpd -S /var/run/udhcpd.conf`.
- **Текущая настройка (сделано):**
  - Backup: `/storage/.cache/usbgadget/network.conf.bak.1784217983` (исходный link-local).
  - `network.conf` перезаписан на `192.168.44.2/24`, HOSTIP `192.168.44.1`.
  - Live-перенастройка: `ip addr del 169.254.170.2/16` + `ip addr add 192.168.44.2/24` + перезапуск `udhcpd` с новой конфигурацией.
  - На persistency: т.к. `network.conf` существует, скрипт при следующем запуске НЕ перегенерирует его, а source-ит наш файл → настройка переживает ребут.

### 2.8 SSH-ключ
- На Mac сгенерирован отдельный ключ **без passphrase**: `~/.ssh/id_ed25519_anbernic` (комментарий `anbernic-h700@MacBook-Pro-4`).
- Публичный ключ дописан в `/storage/.ssh/authorized_keys` (через `base64 -d` поверх SSH по IPv6, т.к. scp на IPv6 zone упал с "Connection closed").
- `~/.ssh/id_rsa` на Mac **с passphrase** — для неинтерактивного логина не годится; поэтому expect-хелпер переключён на `id_ed25519_anbernic` + `IdentitiesOnly=yes`.
- Ранее был также дописан RSA-ключ (`id_rsa.pub`) — можно убрать, если не нужен; пока оставлен.

---

## 3. Итоговая проверка (всё работает)

- [x] Mac получил `192.168.44.1/24` по DHCP от устройства (DHCP ACK от server `192.168.44.2`, lease 86400s).
- [x] SSH по IPv4 `root@192.168.44.2` работает по ключу `id_ed25519_anbernic` (passwordless).
- [x] SSH по IPv6 `root@fe80::2%en13` работает по ключу (fallback).
- [x] Статический IP на устройстве `192.168.44.2/24` персистентен (в `/storage/.cache/usbgadget/network.conf`).
- [ ] Проверить persistency после полной перезагрузки устройства (не делалось — см. ниже).
- [ ] (Опц.) Убрать старый RSA-ключ из `/storage/.ssh/authorized_keys`, оставить только ed25519.

### Нюанс первого ping
Первый `ping 192.168.44.2` после DHCP мог упасть (ARP еще не резолвился). Повторный `ping -S 192.168.44.1 192.168.44.2` резолвит MAC устройства `82:ba:1c:92:78:b1`, после чего хост пингуется. ARP-запись для `192.168.44.2` сохраняется на ~20 мин.

### Как поднять доступ после перезагрузки устройства / Mac
1. Переподключить USB-кабель (если carrier на `en13` `inactive` — см. раздел 4).
2. На Mac: `sudo ipconfig set en13 DHCP` (или просто дождаться — macOS сама запросит DHCP через сервис `Anbernic RG35XX Pro`).
3. Если DHCP не дал IP — `ping -c3 -S 192.168.44.1 192.168.44.2` (принудительный ARP), затем SSH.
4. Если `en13` нет вообще — проверить что на устройстве Network+SSH включены, переподключить кабель.
5. IPv6 link-local `fe80::2%en13` работает сразу, как только carrier `active` — SSH можно поднять даже без IPv4.

---

## 4. Возможные проблемы и обходы

| Симптом | Причина | Решение |
|---|---|---|
| `en13` нет вообще | Устройство не в Network-режиме / кабель только зарядка | Включить Network+SSH в ROCKNIX, переподключить кабель (data-кабель) |
| `en13` есть, `status: inactive` | Сторона устройства не подняла gadget-link | Перезагрузить устройство, убедиться что Network ON, переподключить кабель |
| `en13` active, но `169.254.x` и нет пинга до `192.168.44.2` | На Mac-е не обновился DHCP | `sudo ipconfig set en13 DHCP` |
| IPv4 не отвечает, но нужен доступ | — | Использовать IPv6 link-local `fe80::2%en13` (работает всегда, когда carrier active) |
| ssh по ключу не работает | На Mac выбрался passphrase-ключ `id_rsa` | `-i ~/.ssh/id_ed25519_anbernic -o IdentitiesOnly=yes` (так и делает expect-хелпер) |
| scp на `fe80::2%en13` падает | scp не любит IPv6 zone-id | Передавать файлы через `base64 | ssh ... base64 -d`, либо использовать IPv4 `192.168.44.2` |

---

## 5. Команды для повторной диагностики (шпаргалка)

```bash
# Mac: что увидел USB
ioreg -p IOUSB -w0 -l | grep -A2 Anbernic
# Mac: NCM-привязка
ioreg -c IOUSBHostInterface -w0 -r | grep -B1 -A8 "Anbernic"
# Mac: интерфейс
ifconfig en13
# Mac: соседи IPv6 на en13 (быстрый способ найти устройство)
ping6 -c3 -I en13 ff02::1; ndp -a | grep en13
# Mac: запросить DHCP на en13
sudo ipconfig set en13 DHCP; sleep 3; ifconfig en13 | grep "inet "
# Устройство: состояние gadget (по SSH)
ssh root@fe80::2%en13 'ip addr show gadget; ps | grep udhcpd; cat /storage/.cache/usbgadget/network.conf'
# Устройство: перенастроить gadget live (пример)
ssh root@fe80::2%en13 'ip addr del 169.254.170.2/16 dev gadget; ip addr add 192.168.44.2/24 dev gadget; kill $(cat /var/run/udhcpd.pid); /usr/sbin/udhcpd -S /var/run/udhcpd.conf'
# Устройство: полный restart gadget (рвёт USB-link на Mac — требует переподключения)
ssh root@fe80::2%en13 '/usr/bin/usbgadget restart'
```

---

## 6. Файлы на Mac

- `~/.ssh/id_ed25519_anbernic` / `.pub` — dedicated SSH-ключ для Anbernic.
- `~/Anbernic_H700/anbernic_setup.md` — этот файл.
- `/tmp/anbernic_ssh.exp`, `/tmp/anbernic_scp.exp`, `/tmp/anbernic_setup*.sh`, `/tmp/anbernic_find.sh` — хелперы (во `/tmp`, переживут до перезагрузки Mac).
- `~/anbernic_rescue/` — спасённые читаемые файлы со второй (умирающей) SD-карты (rsync).
- `~/anbernic_rescue_logs/` — логи rsync-спасения.

---

## 7. Вторая SD-карта (слот 2) — деградация и спасение ROM (2026-07-16)

### 7.1 Симптом (от пользователя)
На устройстве две SD: слот 1 — ROCKNIX (`mmcblk0`), слот 2 — оригинальная Anbernic-карта с ROM (`mmcblk1`).
ROCKNIX в меню EmulationStation показывает лишь **часть** игр, и набор **меняется от запуска к запуску**.

### 7.2 Корневая причина — аппаратная деградация карты (НЕ настройка сканера)
Диагностика по SSH (`fe80::2%en13`) показала, что вторая карта умирает аппаратно:

- `mmcblk1: recovery failed!` — **547 раз** за один uptime.
- `I/O error, dev mmcblk1, sector 30226496 op 0x0:(READ)` — физически нечитаемые сектора (повторяется).
- `FAT-fs (mmcblk1p8): error, corrupted directory (invalid entries)`.
- `fsck.fat -n /dev/mmcblk1p8` падает на первом секторе: `Read 512 bytes at 0: Input/output error`.
- Целые директории на устройстве отдают `Input/output error`: `CPS1`, `MAME`, `MSX`, `NAOMI`, `NDS`, `OPENBOR`, `PORTS`, `PSP`, `SATURN`, `SEGA32X`, `SFC/Imgs`, `bios`, а также корневые `save`, `Music`, `bios`, `saves_RA`, `states_RA`, `anbernic`.

**Почему «набор игр меняется от запуска к запуску»:** EmulationStation обходит FAT-директорию, натыкается на повреждённые/нечитаемые записи и обрывает чтение списка → выживают только ROM до точки сбыва. Кэш/порядок чтения меняется между запусками → разный «выживший» набор. Это **не race-condition монтирования** и **не настройка сканера** — карта битая.

### 7.3 Структура оригинальной Anbernic-карты (`mmcblk1`)
8 партиций; нас интересует **p8**:

| Партиция | Размер | ФС | Назначение |
|---|---|---|---|
| mmcblk1p1 | 2.0G | vfat `ROCKNIX`-style boot | boot |
| mmcblk1p2..p7 | мелкие | — | системные/ExtUI Anbernic |
| **mmcblk1p8** | **47.4G** | **FAT32 `NO NAME`** | **ROM-партиция (монтируется на устройстве в `/storage/roms` и `/storage/games-external`, ro)** |

- На устройстве p8 примонтирована **дважды**: `/dev/mmcblk1p8 on /storage/games-external` **и** `/dev/mmcblk1p8 on /storage/roms` (оба ro, vfat). Физически ROM лежат в `Roms/<SYSTEM>/` внутри p8; `/storage/roms/<SYSTEM>` — это она же.
- На p8 занято ~33G, свободно ~14G.

### 7.4 Спасение через USB-кардридер на Mac (работает лучше встроенного слота)
Карта вынута из устройства и вставлена в USB-кардридер (через хаб с доп. питанием). Mac видит её как `/dev/disk8 (external, physical)`.

**Ключевое наблюдение:** Mac-контроллер кардридера дочитывает то, что встроенный слот Anbernic не мог:
- корневые `save`, `bios`, `saves_RA`, `anbernic`, `Music` — на Mac читаются;
- в `Roms/` видно **больше** систем: `A2600`, `A5200`, `A7800`, `A800`, `APPS`, `DOS`, `FC`, `GG`, `GW`, `HBMAME`, `JAVA`, `LYNX`, `MDCD`, `PCE` и т.д.
- но **Partition Offset p8 = 30226432 512-блоков** = тот самый сектор, что отдавал I/O error на устройстве → бэд-блок на самой карте, не зависимо от контроллера.

### 7.5 Процедура спасения (что делалось)

```bash
# 1. На Mac: карта видна как /dev/disk8, p8 = /dev/disk8s8 (FAT32 "NO NAME", 47.4G)
diskutil list external
diskutil info disk8s8   # Partition Offset: 30226432 512-Byte-Device-Blocks (= бэд-сектор)

# 2. Размонтировать (чтобы rsync/dd не конфликтовали)
diskutil unmount /dev/disk8s8
# macOS сама перемонтирует при вставке; отмонтировать и затем:
diskutil mount readOnly /dev/disk8s8   # монтирует в "/Volumes/NO NAME"

# 3. rsync-спасение читаемых файлов (по дереву, с логом пофайловых ошибок)
mkdir -p ~/anbernic_rescue ~/anbernic_rescue_logs
nohup rsync -a --ignore-errors --no-perms --no-owner --no-group --no-times -v \
  "/Volumes/NO NAME/" ~/anbernic_rescue/ \
  >~/anbernic_rescue_logs/rsync_$(date +%Y%m%d_%H%M%S).log 2>&1 &
# macOS rsync 2.6.9 (Apple) — НЕ поддерживает --info=progress2,stats2; только -v.
```

### 7.6 Восстановление — что было сделано (2026-07-17)

Выбран гибридный план: точная загрузочная копия (dd boot+system) + exFAT p8 + ROM из файлового бэкапа.

#### Шаг 1. Файловый бэкап p8 (старая карта → Mac)
- Старая карта в USB-ридере: `/dev/disk8`, p8 = `disk8s8` (FAT32 «NO NAME», 47.4G).
- `rsync -a --ignore-errors --no-perms --no-owner --no-group --no-times -v "/Volumes/NO NAME/" ~/anbernic_rescue/`
- **Результат: 31G, 30164 файлов, 0 ошибок** — Mac-контроллер прочитал p8 ЧИСТО (на устройстве та же область сыпала I/O errors). Полный файловый бэкап в `~/anbernic_rescue/`.
- macOS rsync 2.6.9 (Apple) НЕ поддерживает `--info=progress2,stats2`; только `-v`.

#### Шаг 2. Клонирование boot+system (dd 15G, старая → новая карта)
Новая 64G microSD в отдельном USB-хабе с SD-слотом: `/dev/disk9` (63.2G).
- ROM-партиция p8 источника начинается на offset **30226432 sectors = 15475933184 bytes (14.4G)**. Поэтому клонировали только первые 15G (`count=15360`) — этого хватает на GPT + boot p1 (2.1G) + system p2–p7. p8 не клонировали (там бэд-сектора; зальём из бэкапа).
- Команда (в Terminal Mac, т.к. `osascript do shell script with administrator privileges` падает с `Operation not permitted` — macOS TCC блокирует сырой доступ к `/dev/rdisk*` даже для root; Terminal имеет Full Disk Access):
  ```bash
  diskutil unmountDisk force /dev/disk9
  sudo dd if=/dev/rdisk8 of=/dev/rdisk9 bs=1m count=15360 conv=noerror,sync
  # 15360+0 records in/out, 16106127360 bytes in 2899s (~5.5 MB/s, USB-2)
  diskutil eject /dev/disk9   # может упасть из-за mdsync (Spotlight) — лечится force unmount
  ```
- **Готовность dd к сырой записи на Mac:** нужен Terminal с **System Settings → Privacy & Security → Full Disk Access**. Без этого `dd: /dev/rdisk8: Operation not permitted` даже под sudo.
- **mdsync/Spotlight конфликт:** после dd macOS авто-примонтирует свежесклонированные FAT-тома и `mdsync` держит их → `diskutil eject` падает `Unmount was dissented by PID xxx (mdsync)`. Лечится `diskutil unmountDisk force` или `mdutil -i off` для тома заранее.
- **Дроп цели посередине dd:** на первой попытке полного `dd if=rdisk8 of=rdisk9` целевая карта отвалилась по USB через 9.5 мин (`dd: /dev/rdisk9: Device not configured`), успев 2.7G. Причина — дешёвый USB-хаб мигнул питанием/линком. Стабильнее оказался второй хаб + ограничение `count=15360` (не доходит до бэд-области).

#### Шаг 3. Пересоздать p8 в exFAT (на новой карте)
После dd первые 15G = точная копия источника, включая GPT с 8 партициями. p8 (`disk9s8`) существует в таблице, но контент не клонирован. Переформатировали только p8 в exFAT:
```bash
diskutil eraseVolume ExFAT Roms /dev/disk9s8
# Partition offset: 30226432 sectors (15475933184 bytes) — совпадает с оригиналом!
# Volume size: 47436529664 bytes (44.2G)
```
exFAT выбран намеренно: держит файлы >4G (PSP/SATURN/Dreamcast ISO), FAT32 — нет. Ядро ROCKNIX поддерживает exFAT (проверено: `grep exfat /proc/filesystems` на устройстве).

#### Шаг 4. Копирование ROM из бэкапа → новая p8
```bash
nohup bash -c 'cp -Rv ~/anbernic_rescue/. /Volumes/Roms/' >~/anbernic_rescue_logs/copy_p8.log 2>&1 &
```
- rsync на exFAT падал `mkpath: Permission denied` (noowners на exFAT); `cp -Rv` сработал чисто.
- **Результат: 36G, 61207 файлов, 0 ошибок** за ~70 мин.
- Сравнение с бэкапом 1:1: SFC 416/416, GBA 220/220, GB 373/373, GBC 376/376, MAME 413/413, FBNEO 395/395, N64 15/15, PSP 12/12, SATURN 6/6. 154 системы в `Roms/`, `bios/` на месте.
- Занято 36G / свободно 7.8G на 44G-партиции.

#### Шаг 5. Финал
```bash
mdutil -i off /Volumes/Roms          # отключить Spotlight-индексацию (иначе мешает eject)
diskutil unmount force /dev/disk9s8
diskutil eject /dev/disk9
```
Новая карта извлечена, готова к вставке в слот 2 устройства. Загружается как оригинал (bootability — в p1–p7, точно клонированы), ROM-раздел — чистый exFAT без bad-секторов.

### 7.7 Лог-файлы на Mac
- `~/anbernic_rescue/` — полный файловый бэкап p8 (31G, 30164 файлов).
- `~/anbernic_rescue_logs/rsync_*.log` — лог чтения старой карты.
- `~/anbernic_rescue_logs/dd_boot2_20260717_010745.log` — лог dd (пустой, BSD dd пишет в конце).
- `~/anbernic_rescue_logs/copy_p8_20260717_112935.log` — лог копирования на новую p8.
- `/tmp/askpass.sh` — GUI-askpass хелпер для sudo (не пригодился, Terminal с Full Disk Access надежнее).

### 7.8 Копирование ROM на основную ROCKNIX-карту (2026-07-17)

ROM можно держать прямо на основной (системной) карте в **`/storage/roms/`** (ext4, `mmcblk0p2`). EmulationStation читает пути систем из `es_systems.cfg`: `<path>/storage/roms/<SYSTEM></path>` — всё, что лежит в `/storage/roms/<система>/`, определяется как «своё».

**Критичный нюанс монтирования:** когда в слоте 2 стоит карта, ROCKNIX **автомонтирует её p8 поверх `/storage/roms`** (через udev-правило) — это тенями локальную ext4-директорию `/storage/roms` первой карты. Со вставленной второй картой `/storage/roms` указывает на vfat/exFAT второй карты, НЕ на локальную папку. Чтобы ROM с основной карты работали — вторая карту нужно вынуть (или снять автомонтирование).

#### Процедура (с новой карты в слоте 2 → на основную карту)
Выполнено по SSH (`fe80::2%en13`, ключ `id_ed25519_anbernic`):

```bash
# 1. Снять «тень» второй карты, открыть локальную ext4 /storage/roms
umount /storage/roms
# теперь /storage/roms — пустая локальная директория на mmcblk0p2 (ext4)

# 2. Копировать ROM со второй карты (exFAT, /storage/games-external) на основную (ext4, /storage/roms)
nohup rsync -a --info=progress2 /storage/games-external/Roms/ /storage/roms/ > /storage/roms_copy.log 2>&1 &

# 3. После завершения (to-chk=0/33023, 100%):
#    source 32.1G on exFAT (128K clusters) → target 29.3G on ext4 (4K blocks)
#    файлы 32645 = 32645, 154 системы, 0 ошибок, ~20 MB/s, 24:51
```

Результат: 154 системы, 32645 файлов на `/storage/roms` (ext4, основная карта). Занято 29.5G, свободно 26.6G.

#### Чтобы ROM с основной карты работали после перезагрузки
**Вынуть вторую карту из слота 2** перед ребутом. Иначе udev снова примонтирует `mmcblk1p8` поверх `/storage/roms`, и EmulationStation будет читать ROM с exFAT-карты, а не с локальной ext4-копии. После выемки карты и ребута `/storage/roms` = локальная директория со всеми 32645 ROM.

#### Альтернатива (без второй карты): копирование по SSH с Mac
Если второй карты нет под рукой, можно залить из бэкапа на Mac по USB-NCM (медленно, ~36G через gadget):
```bash
rsync -a ~/anbernic_rescue/Roms/ root@fe80::2%en13:/storage/roms/
```

### 7.9 Перенос ROM на основную карту — финальная реализация и грабли (2026-07-17)

#### Грабль #1: bind-mount `/storage/roms` → `/games-internal/roms`
ROCKNIX на boot делает `mount --bind /games-internal/roms /storage/roms` (ext4, partition root subpath `/games-internal/roms`). Когда в слоте 2 стоит карта, её p8 монтируется поверх `/storage/roms` (и `/storage/games-external`), тенями bind.

Канонический путь ROM на основной карте: **`/games-internal/roms/<SYSTEM>/`** (ext4), доступен через bind как `/storage/roms/<SYSTEM>/`. `es_systems.cfg` ожидает **lowercase** имена: `<path>/storage/roms/sfc</path>`, `gba`, `mame`, `n64`, `psp`, `cps1`, `fbneo`, `megadrive`, `pcengine`, `famicom`, `gamegear`, `atari2600` и т.д.

#### Грабль #2: при `umount /storage/roms` rsync пишет в точку монтирования `/roms` (ext4 root), НЕ в `/games-internal/roms`
Когда я сделал `umount /storage/roms` (снять exFAT-карту) и `rsync ... /storage/roms/`, я писал в директорию-точку-монтирования `/roms` (ext4 partition root path `/roms`), а не в bind-источник `/games-internal/roms`. После ребута bind снова накрыл `/roms` → данные стали невидимы (df показывал 30G занято, du 1G). 

Доступ к скрытым данным: `umount /storage/roms` → открывает `/roms` (ext4 root). Перенос в правильное место: `rsync -a --remove-source-files /roms/<UPPER>/ /games-internal/roms/<lower>/`.

#### Грабль #3: exFAT (case-insensitive) vs ext4 (case-sensitive)
Вторая карта (exFAT) хранила системы в **UPPERCASE** (`SFC`, `GBA`, `MAME`, `N64`, `PSP`, `CPS1`...). На exFAT это работало (case-insensitive → `sfc` резолвился в `SFC`). На ext4 (case-sensitive) `es_systems.cfg` ищет lowercase `sfc`, а `SFC` — отдельная папка → ES не находил игры.

Решение: перенос с **case-mapping** UPPER→lower. 128 папок совпали по регистру (lowercase-трасформация), 19 потребовали явного маппинга:
```
A2600→atari2600  A5200→atari5200  A7800→atari7800  A800→atari800
FC→famicom  GG→gamegear  GW→gameandwatch  JAVA→j2me  LYNX→atarilynx
MD→megadrive  MDCD→megacd  PCE→pcengine  PCECD→pcenginecd
PICO→pico-8  POKE→pokemini  PS→psx  SMS→mastersystem  VB→virtualboy  WS→wonderswan
```
Системы без es-маппинга (APPS, DOS, HBMAME, ONS, PGM2, VARCADE, backups) — оставлены в `/roms` (скрыты под bind, ~762M, безвредно).

#### Грабль #4: старые `gamelist.xml` неполные
С exFAT-карты скопировались неполные gamelist-ы (sfc: 32 игры вместо 415). ES показывает то, что в gamelist, а не реальные ROM. Удалить старые gamelist-ы и запустить **«UPDATE GAMELISTS»** из меню ES UI (Settings → Update Gamelists) — ES сгенерирует заново по полным папкам.

Внимание: EmulationStation на этом build НЕ имеет REST API для удалённого триггера `reloadGamelists()` (web-сервис на :80 только отдаёт статичную страницу). Только через UI устройства.

#### Финальная процедура (выполнено)
```bash
# 1. Снять bind, открыть /roms (скрытые uppercase данные)
mount | grep '/storage/roms'   # проверить, что bind активен
umount /storage/roms

# 2. Перенести ROM в bind-источник с case-mapping (128 case-match + 19 явный map)
rsync -a --remove-source-files /roms/<UPPER>/ /storage/games-internal/roms/<lower>/
# (bios, pico-8, savestates — тоже перенести в DST)

# 3. Восстановить bind
mount --bind /storage/games-internal/roms /storage/roms

# 4. Удалить старые неполные gamelist.xml (резерв в /storage/roms_old_gamelists_backup)
find /storage/roms -maxdepth 2 -name 'gamelist.xml' -delete   # ОСТОРОЖНО: только gamelist, не ROM
# ВАЖНО: НЕ запускать `find /storage/roms -type d -empty -delete` пока это bind — удалит пустые scaffold-системы (безвредно, но изменит набор видимых систем)

# 5. Перезапустить EmulationStation
systemctl restart essway   # сервис EmulationStation-with-Sway

# 6. На устройстве: UI → Update Gamelists (единственный способ сгенерировать gamelist)
```

Результат: 52222 файла, 35 систем с ROM на основной карте (ext4, `/games-internal/roms`), bind в `/storage/roms`. ES после Update Gamelists покажет полный стабильный набор игр с основной карты, без зависимости от слота 2.

#### Сервис EmulationStation на ROCKNIX
- `essway.service` (EmulationStation-with-Sway) — активный сервис, `systemctl restart essway` для рестарта ES.
- `emustation.service` — dead (не используется).
- Лог ES: `/var/log/es_log.txt` (не `/var/log/emulationstation.log`).

#### Грабль #5: macOS AppleDouble `._*` файлы (14243 шт.)
Копирование через macOS (`cp -R`, Finder) создаёт в каждой папке файл `._<name>` — AppleDouble resource-fork metadata (4KB). На exFAT они безвредны, но при переносе на ext4 через rsync они копируются как обычные файлы. ES подхватывает их (расширение `._Foo.p8` заканчивается на `.p8` → матчит `<extension>`), показывает в меню как «двойников» настоящих ROM, и при запуске падает (4KB metadata, не настоящий ROM). Симптом: игры не запускаются, в меню видны дубликаты.

**Fix:** удалить весь macOS-мусор после любого копирования через Mac:
```bash
find /storage/roms -name '._*' -type f -delete
find /storage/roms -name '.DS_Store' -type f -delete
# или на самом устройстве: нижняя панель → Remove ._ Files (lowerdeck-скрипт)
```
**Профилактика:** при `rsync`/`cp` с Mac всегда добавлять `--exclude='._*' --exclude='.DS_Store' --exclude='._.DS_Store'`.

#### Грабль #6: `Imgs/` субдиректория показывает как игры в pico-8
Многие системы имеют `Imgs/` (box art, .png). Для большинства систем ES не матчит `.png` (расширение sfc = `.smc .fig .sfc .swc .zip .7z`) → `Imgs/` не видна. Но **pico-8** имеет `<extension>.p8 .png</extension>` — поэтому `Imgs/*.png` матчатся и ES показывает папку `Imgs` (с folder-иконкой) и/или отдельные .png как игры. **Fix:** удалить `Imgs/` из `/storage/roms/pico-8/` (это box art, не нужны для pico-8 картриджей). Аналогично — следить за системами, где расширение включает `.png`/`.jpg`/`.bin` (могут ловить artwork/metada).

### 7.7 Возможные проблемы и обходы (ROM/SD)

| Симптом | Причина | Решение |
|---|---|---|
| ES показывает часть игр, набор меняется | Вторая SD деградирует (bad blocks + FAT corruption) | Спасать данные → заменить карту; НЕ fsck-ом |
| `fsck.fat -n /dev/mmcblk1p8` падает `Read 512 bytes at 0: I/O error` | Аппаратный bad-сектор в начале партиции | Карта под замену; спасать через `dd conv=noerror,sync` или rsync с Mac-контроллера |
| Кардридер не появляется в `diskutil list` | Хаб без питания / ридер не дощёлкнут / пассивный хаб | Подать питание хабу, переткнуть ридер (лучше напрямую в Mac), щёлкнуть карту |
| macOS rsync ругается на `--info=progress2` | Apple rsync 2.6.9 старый | Использовать `-v` без `--info=` |
### 7.10 Возможные проблемы и обходы (ROM/SD)

---

## 8. sherpa-onnx STT (распознавание русской речи, on-device) — 2026-07-17

### 8.1 Цель
Локальное (on-device, без облака) распознавание русской речи на Anbernic для будущего thin-client к PI агенту. Кандидат — sherpa-onnx с Zipformer-transducer моделями (k2-fsa). На устройстве: Allwinner H700 aarch64, 976 MiB RAM, 4 ядра, ROCKNIX 20260628.

### 8.2 Установка (всё в `/storage/sherpa-onnx`)

**Почему static-сборка:** на device нет места в `/` (loop, 1.1G, 0 free) и нет toolchain для сборки. Prebuilt static-aarch64 тарбол с HuggingFace — один бинарник, нужны только libc/libm/libpthread/libdl (все есть в ROCKNIX). Libasound НЕ нужен для static-сборки `sherpa-onnx-vad-microphone-offline-asr` (он линкуется статически, кроме системных libc).

**Установлено:**
- Бинарники: `/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/bin/` (455 МБ всего, все утилиты sherpa-onnx-*).
- Модели:
  - `sherpa-onnx-zipformer-ru-int8-2025-04-20/` — int8, encoder 67.6 МБ (точнее, свежее).
  - `sherpa-onnx-small-zipformer-ru-2024-09-18/` — small int8, encoder 23.9 МБ (быстрее, легче).
- VAD: `silero_vad.onnx` (629 КБ).
- Helper: `/storage/sherpa-onnx/asr-mic.sh` — запуск распознавания с микрофона.

**Команды установки (выполнялось по SSH через WiFi-интернет устройства):**
```bash
mkdir -p /storage/sherpa-onnx && cd /storage/sherpa-onnx
# Устройство имеет интернет через wlan0 — качаем напрямую, не через USB-gadget
curl -L -o sherpa-onnx-static.tar.bz2 "https://huggingface.co/csukuangfj/sherpa-onnx-libs/resolve/main/aarch64/sherpa-onnx-v1.10.45-linux-aarch64-static.tar.bz2"
curl -L -o silero_vad.onnx "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx"
curl -L -o ru-int8.tar.bz2 "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-zipformer-ru-int8-2025-04-20.tar.bz2"
curl -L -o ru-small.tar.bz2 "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-small-zipformer-ru-2024-09-18.tar.bz2"
tar xf sherpa-onnx-static.tar.bz2
tar xf ru-int8.tar.bz2
tar xf ru-small.tar.bz2
rm -f *.tar.bz2   # освободить ~330 МБ
```

### 8.3 Тест offline-распознавания (test_wavs) — РАБОТАЕТ

Обе модели корректно распознали `test_wavs/0.wav` → `" я тебя люблю"`.

| Модель | Encoder | RTF | Inference | Total (вкл. load) |
|---|---|---|---|---|
| int8 2025-04-20 | 67.6 МБ | 0.259 | 2.39 с (9.24 с аудио) | **47 с** |
| small 2024-09-18 int8 | 23.9 МБ | 0.192 | 1.77 с (9.24 с аудио) | **43 с** |

**Ключевое наблюдение:** обе модели в 4–5 раз быстрее real-time на инференсе, НО **загрузка модели ~40–45 с** (onnxruntime init + чтение encoder с SD). Для микрофонного streaming-режима это **одноразовый startup** — после загрузки распознавание real-time. Для thin-client надо держать процесс живым (не рестартить на каждую фразу).

Запуск offline-теста:
```bash
cd /storage/sherpa-onnx
BIN=sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-offline
M=sherpa-onnx-zipformer-ru-int8-2025-04-20
$BIN --tokens=$M/tokens.txt --encoder=$M/encoder.int8.onnx --decoder=$M/decoder.onnx --joiner=$M/joiner.int8.onnx --num-threads=4 $M/test_wavs/0.wav
```

### 8.4 Запуск с USB-микрофоном (VAD + offline ASR)

**Требуется:** USB-микрофон (появится как `card 1`, capture device `plughw:1,0`). Встроенный H616-кодек (card 0) имеет **только playback** (`pcmC0D0p`), capture-устройства на нём нет — USB-микрофон обязателен.

**ВАЖНО — потеря USB-gadget при подключении микрофона:** единственный USB-порт занят микрофоном → устройство переключает USB-контроллер из gadget-режима в host-режим. При этом:
- `en13` на Mac **исчезает**, `192.168.44.2` и `fe80::2%en13` **недоступны**.
- WiFi (wlan0) обычно переподключается сам через ~30–60 сек. Если не ожил — включить Network в ROCKNIX UI.
- **Канонический SSH-доступ при занятом USB-порте — через WiFi:** `ssh -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209`. Ключ `id_ed25519_anbernic` работает по обоим каналам.

**Тест 2026-07-17 — РАБОТАЕТ:** запись 6 сек с USB-микрофона (LCS USB Audio, `plughw:1,0`), фраза «пять одиннадцать двенадцать тринадцать четырнадцать пятнадцать» → обе модели распознали **100% точно**.

| Модель | Inference | RTF | Точность |
|---|---|---|---|
| int8 2025-04-20 | 1.71 с (6 с аудио) | 0.285 | идеально (15/15 числительных) |
| small 2024-09-18 int8 | 1.21 с | 0.203 | идеально (15/15) |

Сигнал: RMS 426, peak 3619 — микрофон пишет чисто.

**Грабль #1 — `~/.asoundrc` в `/storage`, а не `/root`:** HOME на устройстве = `/storage` (не `/root`), поэтому ALSA-конфиг должен быть `/storage/.asoundrc`.

**Грабль #2 — PipeWire перехватывает default ALSA:** на ROCKNIX запущен `pipewire` + `pipewire-pulse` (PID 376/395), и `default` PCM указывает на PipeWire, не на hardware. Бинарники sherpa-onnx типа `*-microphone-*` (на базе PortAudio) возвращают `Num devices: 0, No default input device found` — PortAudio не видит USB-микрофон через PipeWire. **Решение — использовать `sherpa-onnx-alsa-offline` (прямой ALSA, без PortAudio) с позиционным `device_name`**:
```bash
/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-alsa-offline \
  --tokens=.../tokens.txt --encoder=.../encoder.int8.onnx --decoder=.../decoder.onnx --joiner=.../joiner.int8.onnx \
  --num-threads=4 --model-type=transducer plughw:1,0
```

**Грабль #3 — `sherpa-onnx-alsa-offline` ждёт Enter (Push-To-Enter):** он не free-running, читает stdin для push-to-talk. Для авто-режима лучше связка `arecord` → WAV → `sherpa-onnx-offline`, либо `sherpa-onnx-vad-alsa` (VAD пишет WAV-сегменты) + `sherpa-onnx-offline`.

**Грабль #4 — `sherpa-onnx-vad-microphone-offline-asr` не принимает `device_name`:** у него нет позиционного аргумента устройства, читает PortAudio default. На ROCKNIX с PipeWire → `No default input device found`. Не использовать на этом устройстве; использовать `sherpa-onnx-alsa-offline` (с `plughw:1,0`).

**Рабочий пайплайн «запись → распознавание» (без VAD):**
```bash
# 1. Записать 6 сек с USB-микрофона
arecord -D plughw:1,0 -r 16000 -f S16_LE -c 1 -d 6 /tmp/voice.wav
# 2. Проверить уровень (не тишина ли) — Python на устройстве есть:
python3 -c "import wave,math; w=wave.open('/tmp/voice.wav'); f=w.readframes(w.getnframes()); s=[int.from_bytes(f[i:i+2],'little',signed=True) for i in range(0,len(f),2)]; rms=math.sqrt(sum(x*x for x in s)/len(s)); print(f'peak={max(abs(x) for x in s)} RMS={rms:.1f}')"
# 3. Распознать (int8):
cd /storage/sherpa-onnx; M=sherpa-onnx-zipformer-ru-int8-2025-04-20
sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-offline \
  --tokens=$M/tokens.txt --encoder=$M/encoder.int8.onnx --decoder=$M/decoder.onnx --joiner=$M/joiner.int8.onnx \
  --num-threads=4 /tmp/voice.wav
# 4. Вывод: {"text": " ...", "timestamps": [...], ...}
```

**Helper `/storage/sherpa-onnx/asr-mic.sh`** (создан в прошлой сессии) использует `vad-microphone-offline-asr` — на этом устройстве **не работает** из-за PipeWire/PortAudio. Заменить на версию с `alsa-offline` или пайплайном arecord→offline (TODO).

### 8.5 Возможные проблемы и обходы (STT)

| Симптом | Причина | Решение |
|---|---|---|
| `arecord -l` пусто (нет CAPTURE) | USB-микрофон не подключён / не распознан | Переткнуть; `dmesg | grep -iE "usb\|uac\|snd"` — должен появиться `uac`/`snd-usb-audio` |
| capture device на card 0 (H616) | встроенный кодек без capture | использовать только USB-микрофон (`plughw:1,0`) |
| `sherpa-onnx-vad-microphone-offline-asr: cannot open device plughw:1,0` | неверный номер карты | `arecord -l` → `plughw:<card>,<device>` |
| долгий startup (~45 с) | загрузка onnxruntime + encoder с SD | нормально; держать процесс живым, не рестартить на фразу |
| `ldd: not a dynamic executable` | static-сборка | ожидаемо; бинарник самодостаточен |
| мало RAM (976 MiB) | int8 encoder + onnxruntime ~200 MiB | int8 модель влезает с запасом; full-precision (290 МБ) — не рисковать |

### 8.6 Файлы на устройстве
- `/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/bin/` — все бинарники (455 МБ)
- `/storage/sherpa-onnx/sherpa-onnx-zipformer-ru-int8-2025-04-20/` — int8 модель (70 МБ)
- `/storage/sherpa-onnx/sherpa-onnx-small-zipformer-ru-2024-09-18/` — small модель (115 МБ, вкл. full-precision encoder.onnx 86 МБ — можно удалить если не нужен)
- `/storage/sherpa-onnx/silero_vad.onnx` — VAD (629 КБ)
- `/storage/sherpa-onnx/asr-mic.sh` — helper запуска с микрофоном

### 8.7 TODO / next steps
- [x] Подключить USB-микрофон, проверить `arecord -l` → `plughw:1,0` — **сделано 2026-07-17**
- [x] Записать 6 сек теста: `arecord -D plughw:1,0 -r 16000 -f S16_LE -c 1 -d 6 /tmp/voice.wav` — **сделано**
- [x] Offline-распознавание речи с микрофона — **РАБОТАЕТ, 100% точность на тестовой фразе**
- [ ] Переписать `asr-mic.sh` на рабочий пайплайн (`arecord`→`sherpa-onnx-offline` или `sherpa-onnx-vad-alsa`+`sherpa-onnx-offline`), т.к. `vad-microphone-offline-asr` не работает на ROCKNIX из-за PipeWire/PortAudio
- [ ] Настроить live VAD-режим: связка `sherpa-onnx-vad-alsa` (пишет wav-сегменты при детекте речи) + `sherpa-onnx-offline` на каждый сегмент → real-time распознавание
- [ ] Обернуть процесс в WebSocket-релей → `pi --mode rpc` (thin-client архитектура к PI агенту)

---

## 9. STT-приложение «PI Link» — PortMaster-порт (streaming, int8) (обновлено 2026-07-22)

### 9.1 Что это
PortMaster-порт на **Rust + egui** (eframe), кросс-компилированный с Mac под aarch64-unknown-linux-gnu. **Одно приложение — PI Link** — использует только int8 streaming-модель (sherpa-onnx Zipformer small ru vosk int8). UI 640×480 — **одно полноэкранное текстовое поле**, модель грузится при старте приложения (спавн `sherpa-onnx-online-websocket-server` в `App::new`). Статус — увеличенная pill-плашка справа сверху (LOADING… / READY / ● LISTENING / DONE / ERROR). Кнопка-микрофон убрана. Управление: A=Start/Stop, Y=Clear, L2/R2=Scroll, B=Exit.

**История:**
- (2026-07-17) «STT Comparator» — две панели, кнопка-микрофон, переключение моделей сменой фокуса. Устарела.
- (2026-07-18) Single-model, два приложения `STT INT8` / `STT FULL` (модель — аргумент CLI).
- (2026-07-22) **Ребрендинг в «PI Link»**: оставлена только int8-модель, full-вариант убран. Cargo-пакет/бинарь `stt-comparator` → `pi-link`, директория порта `sttcomparator/` → `pilink/`, gptk `sttcomparator.gptk` → `pilink.gptk`, launch-скрипт `PI-Link.sh`, заголовок окна/UI «PI Link». Старые `STT Comparator.sh` / `STT INT8.sh` / `STT FULL.sh` удалены.

### 9.1.1 Сохранение текста при новой записи
Старт новой записи (A) **НЕ стирает** предыдущий распознанный текст (`final_segments` сохраняется в `start_listening`). Новый текст дописывается через пробел. Очистка — только по Y/Backspace (`clear_text`).

### 9.1.2 Warmup-окно (защита от gptokeyb)
При запуске из ES приложение иногда закрывалось через секунду — gptokeyb при старте инжектирует Esc (залипшие кнопки геймпада / init-импульс), а приложение выходило по Esc мгновенно. Решение: в `update()` первые 3 секунды (`self.born.elapsed() < 3s`) клавиши игнорируются.


### 9.2 Стек и сборка
- **Язык:** Rust 1.96, `eframe`/`egui` 0.29, immediate-mode UI, backend `glow` (OpenGL/EGL).
- **Кросс-компиляция с Mac:** `rustup target add aarch64-unknown-linux-gnu` + `brew install zig` + `cargo install cargo-zigbuild`. Zig предоставляет libc, никаких Docker/кросс-gcc не нужно.
  ```bash
  cd ~/Projects/PIAssistent/stt-comparator
  cargo zigbuild --release --target aarch64-unknown-linux-gnu
  # бинарник: target/aarch64-unknown-linux-gnu/release/pi-link  (8.3 MB, ELF aarch64, glibc 2.0.0)
  ```
- Динамические зависимости только `libc/libm/libpthread/libdl` — всё есть в ROCKNIX. egui/winit тянет libwayland-client/libxkbcommon/libX11/libEGL/libGLESv2/libgbm — **все присутствуют** в `/usr/lib` устройства.

### 9.3 Дисплей-сервер на устройстве — **Sway (Wayland)**, не X11
- ROCKNIX поднимает `sway` (Wayland compositor) + `essway.service` (EmulationStation under Sway).
- Окружение ES-сессии: `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:0.0`, `XDG_RUNTIME_DIR=/var/run/0-runtime-dir`, `SDL_VIDEODRIVER=wayland`. **Это окружение наследуется портами при запуске из ES.**
- eframe/winit успешно коннектится к `wayland-1` и создаёт окно (проверено: окно `floating_con name="PI Link"` 640×480, app_id=null).
- **Грабль #1 — app_id=null:** winit не задаёт app_id, поэтому `swaymsg "[app_id=\"…\"] focus"` не работает. Фокусировать нужно по title: `[title="PI Link"]`.
- **Грабль #2 — ES удерживает фокус:** при запуске приложения из SSH (ES уже запущена) Sway НЕ автофокусит новое окно, ES остаётся `focused=True`. gptokeyb инжектирует клавиши, но они не доходят до нашего окна. Решение — в launch-скрипте явный `swaymsg '[title="PI Link"] focus,fullscreen enable'` после старта. При запуске из ES-меню портов фокус, скорее всего, перейдёт сам, но swaymsg-блок в скрипте — как страховка.
- Скриншот: `grim /tmp/x.png` (Wayland). Чёрный 972-байтный PNG = окно не в фокусе/не отрендерено; ~50 КБ = реальный UI. Для анализа цвета без PIL: Python `zlib.decompress` IDAT + scanlines.

### 9.4 Управление (геймпад → gptokeyb → клавиши)
gptokeyb читает геймпад через evdev и инжектирует клавиши через uinput; sway видит uinput-устройство; winit получает key events. Файл маппинга `pilink.gptk`:
```
a = enter          # start/stop streaming
b = esc            # exit
x = x              # clear text (alias)
y = backspace      # clear text
up/down = up/down  # scroll text field
l2 = pageup        # scroll up
r2 = pagedown      # scroll down
start = esc        # exit
```
Приложение слушает: `Enter/Space` → trigger, `ArrowUp/Down/Tab` → focus, `Backspace` → clear, `X` → clear all, `Esc` → exit.

### 9.5 Структура порта на устройстве
```
/storage/roms/ports/
  PI-Link.sh          ← launch-скрипт (ES сканирует .sh в КОРНЕ ports)
  gamelist.xml               ← metadata для ES (имя/описание/cover)
  pilink/
    pi-link.aarch64   ← 8.3 MB бинарник
    pilink.gptk       ← маппинг геймпада
    port.json                ← PortMaster-метаданные
    gameinfo.xml             ← ES-метаданные (альтернативно gamelist)
    README.md                ← описание порта
    cover.png                ← 640×480 обложка для ES (из screenshot)
    screenshot.png           ← скриншот для PortMaster-каталога
```
**Грабль #3 — ES сканирует только .sh в корне `/storage/roms/ports/`, не в подкаталогах.** Поэтому launch-скрипт лежит в корне, а бинарник — в `pilink/`. Путь `/$directory/ports/pilink` ($directory=roms) работает, т.к. `/roms` → `/storage/roms` (symlink).

### 9.6 Запуск
Из EmulationStation: **Ports** → **PI Link** → A. После старта — swaymsg фокусит/фуллскринит окно. Первый запуск: ~45 с загрузка модели (onnxruntime + encoder с SD), затем streaming-распознавание в реальном времени (текст появляется по мере речи). На B/Esc — выход, возврат в ES.
Прямой запуск по SSH (для теста): `/storage/roms/ports/PI-Link.sh`.

### 9.7 Переменные окружения из control.txt (для справки)
- `GPTOKEYB=" /roms/ports/PortMaster/gptokeyb -1"` (пробел в начале — норма для control.txt)
- `DEVICE_ARCH=aarch64`, `CFW_NAME=ROCKNIX`, `directory=roms`, `ESUDO=` (пусто на ROCKNIX)
- `DISPLAY_WIDTH=640`, `DISPLAY_HEIGHT=480`, `DEVICE_RAM=1` (ГБ), `ANALOG_STICKS=2`
- `SWAYSOCK=/var/run/0-runtime-dir/sway-ipc.0.sock` — для swaymsg (НЕ задаётся control.txt, вычисляется в launch-скрипте).

### 9.8 TODO / next
- [ ] Тест с геймпада на устройстве: A → запись → текст. (Удалённо нельзя — нет ydotool/wtype для инжекта клавиш в Wayland-окно.)
- [ ] Опц.: заменить glow-бэкенд eframe на wgpu, если возникнут GL-проблемы на GPU H700 (Mali-G31).
- [ ] Опц.: live VAD-режим (continious listening) вместо push-to-talk 5 с.

---

## 10. PI RPC протокол (документация https://pi.dev/docs/latest/rpc)

**Дата добавления:** 2026-07-23
**Источник:** https://pi.dev/docs/latest/rpc (полная выборка)

### 10.1 Архитектура RPC-режима

PI agent запускается headless:
```
pi --mode rpc [options]
```

Ключевые опции:
- `--provider <name>` — LLM provider (anthropic, openai, google, ...)
- `--model <pattern>` — ID модели (`provider/id[:thinking]`)
- `--name <name>` / `-n <name>` — display-name сессии
- `--no-session` — без persistence
- `--session-dir <path>` — кастомная директория сессий

**Транспорт: JSONL через stdin/stdout.**
- Команды → stdin (один JSON-объект на строку, разделитель `\n`)
- Ответы ← stdout (JSON с `type: "response"`)
- События ← stdout (JSON events, без поля `id`)

⚠️ **Важно:** строго LF (`\n`) как разделитель. Node.js `readline` НЕ подходит (он сплитит также на `U+2028`/`U+2029`). Для Rust — использовать ручное чтение по `\n`.

Все команды поддерживают опциональный `id` для request/response корреляции.

### 10.2 Основные команды

| Команда | Назначение |
|---|---|
| `prompt` | Отправить user prompt (с опц. images, streamingBehavior) |
| `steer` | Steering-сообщение во время работы агента |
| `follow_up` | Follow-up после завершения агента |
| `abort` | Прервать текущую операцию |
| `new_session` | Новая сессия |
| `get_state` | Текущее состояние (модель, стриминг, компакция, ...) |
| `get_messages` | Все сообщения разговора |
| `set_model` | Переключить модель (provider + modelId) |
| `cycle_model` | Следующая модель |
| `get_available_models` | Список всех моделей |
| `set_thinking_level` | off/minimal/low/medium/high/xhigh/max |
| `set_steering_mode` | all / one-at-a-time |
| `set_follow_up_mode` | all / one-at-a-time |
| `compact` | Ручная компакция контекста |
| `set_auto_compaction` | вкл/выкл авто-компакцию |
| `set_auto_retry` | вкл/выкл авто-retry на 5xx/rate limit |
| `bash` | Выполнить shell-команду (без LLM tool call) |
| `abort_bash` | Отменить running bash |
| `get_session_stats` | Токены, стоимость, контекст |
| `export_html` | Экспорт в HTML |
| `switch_session` | Переключить файл сессии |
| `fork` | Форк от user message |
| `clone` | Дублировать текущую ветку |
| `get_entries` | Все entries (append-only, с курсором since) |
| `get_tree` | Сессия как дерево |
| `get_last_assistant_text` | Текст последнего assistant-ответа |
| `set_session_name` | Display name сессии |
| `get_commands` | Доступные команды (extensions, prompts, skills) |

#### Формат prompt:
```json
{"id": "req-1", "type": "prompt", "message": "Hello!"}
```

С изображениями:
```json
{"type": "prompt", "message": "...", "images": [{"type": "image", "data": "base64...", "mimeType": "image/png"}]}
```

Во время streaming — указать `streamingBehavior`:
- `"steer"` — доставить после текущего turn (tool calls), перед следующим LLM-вызовом
- `"followUp"` — доставить когда агент полностью завершится

### 10.3 События (events stream)

| Событие | Описание |
|---|---|
| `agent_start` | Начало обработки |
| `agent_end` | Один low-level run завершён (может быть retry) |
| `agent_settled` | Полная стабилизация (нет retry, compaction retry, queued continuation) |
| `turn_start` / `turn_end` | Turn = assistant response + tool calls + results |
| `message_start` / `message_end` | Message begins/completes |
| `message_update` | Streaming delta (text, thinking, toolcall) |
| `tool_execution_start/update/end` | Tool execution lifecycle |
| `queue_update` | Steering/follow-up queue changed |
| `compaction_start` / `compaction_end` | Compaction lifecycle |
| `auto_retry_start` / `auto_retry_end` | Auto-retry lifecycle |
| `summarization_retry_*` | Retry для summarization ошибок |
| `extension_error` | Extension threw error |

#### Ключевой event для streaming: `message_update`
```
{
  "type": "message_update",
  "message": {...},
  "assistantMessageEvent": {
    "type": "text_delta",
    "contentIndex": 0,
    "delta": "Hello ",
    "partial": {...}
  }
}
```

Delta types: `start`, `text_start`, `text_delta`, `text_end`, `thinking_start`, `thinking_delta`, `thinking_end`, `toolcall_start`, `toolcall_delta`, `toolcall_end`, `done`, `error`.

#### agent_settled — главный сигнал завершения
Когда приходит `agent_settled`, агент полностью завершил работу (нет pending retry, compaction, follow-up). Это сигнал для UI что сессия перешла в Done/WaitingUserInput.

### 10.4 Extension UI протокол

Extensions могут запрашивать user interaction через `extension_ui_request`/`extension_ui_response` (подпротокол поверх base JSONL).

**Dialog methods** (блокирующие, требуют ответа):
- `select` — выбор из списка → `value`
- `confirm` — yes/no → `confirmed: true/false`
- `input` — свободный текст → `value`
- `editor` — multiline → `value`

**Fire-and-forget** (без ответа):
- `notify`, `setStatus`, `setWidget`, `setTitle`, `set_editor_text`

Это важно для Task 06 (AnswerSelector) — PI agent через extension может запрашивать выбор варианта ответа.

### 10.5 Типы сообщений

#### UserMessage:
```json
{"role": "user", "content": "Hello!", "timestamp": 1733234567890, "attachments": []}
```

#### AssistantMessage:
```json
{
  "role": "assistant",
  "content": [
    {"type": "text", "text": "Hello!"},
    {"type": "thinking", "thinking": "..."},
    {"type": "toolCall", "id": "call_123", "name": "bash", "arguments": {"command": "ls"}}
  ],
  "api": "anthropic-messages",
  "provider": "anthropic",
  "model": "claude-sonnet-4-20250514",
  "usage": {"input": 100, "output": 50, ...},
  "stopReason": "stop"
}
```

#### ToolResultMessage:
```json
{
  "role": "toolResult",
  "toolCallId": "call_123",
  "toolName": "bash",
  "content": [{"type": "text", "text": "..."}],
  "isError": false
}
```

### 10.6 Модель (Model object):
```json
{
  "id": "claude-sonnet-4-20250514",
  "name": "Claude Sonnet 4",
  "api": "anthropic-messages",
  "provider": "anthropic",
  "baseUrl": "https://api.anthropic.com",
  "reasoning": true,
  "input": ["text", "image"],
  "contextWindow": 200000,
  "maxTokens": 16384,
  "cost": {"input": 3.0, "output": 15.0, "cacheRead": 0.3, "cacheWrite": 3.75}
}
```

### 10.7 Транспорт для PI Link (Anbernic → Mac)

**Факт:** PI RPC — это JSONL over stdin/stdout процесса. Anbernic подключается к Mac по WiFi (`192.168.1.209`) или по USB CDC-NCM (`192.168.44.2`).

**Варианты моста:**

| Вариант | Схема | Плюсы | Минусы |
|---|---|---|---|
| A: SSH + stdio relay | `ssh mac 'pi --mode rpc'` → stdin/stdout over SSH | Простейший, без доп. серверов | Один SSH per session, нужно управлять mux |
| B: TCP stdio relay на Mac | На Mac: `socat TCP-LISTEN:9900 ... | pi --mode rpc`; на Anbernic: TCP socket → 9900 | Простой TCP, легко в Rust | Нужно держать relay-процесс на Mac |
| C: WebSocket wrapper на Mac | На Mac: HTTP/WS server → relay в pi --mode rpc | Самый гибкий, мульти-сессия | Нужно писать WS-сервер |
| D: HTTP SSE wrapper | На Mac: POST /prompt → SSE events | REST-подобный, легко отлаживать | Нужно писать HTTP-сервер |

**Рекомендация: Вариант B (TCP stdio relay)** — минимальный код и на Mac, и на Anbernic. Rust `TcpStream` на Anbernic, `socat` или простейший relay-скрипт на Mac.

Альтернатива: **Вариант A (SSH tunnel)** — если не хочется держать отдельный relay, можно `ssh -T mac 'pi --mode rpc --no-session'` и читать stdin/stdout через SSH-канал.

### 10.8 Маппинг PiRpcClient методов (stub → real)

| Stub метод | RPC команда | Комментарий |
|---|---|---|
| `new()` | `spawn("pi --mode rpc ...")` или TCP connect | Инициализация процесса/соединения |
| `start_session(prompt)` | `{"type": "prompt", "message": "..."}` | + слушать events до `agent_settled` |
| `send_message(content)` | `{"type": "follow_up", "message": "..."}` | Если агент ещё работает; или `prompt` если settled |
| `poll()` | Читать stdout lines, парсить events | text_delta → append to msg, agent_settled → Done |
| `close_session()` | `{"type": "abort"}` + close | Отмена + закрытие |
| `set_model(model)` | `{"type": "set_model", "provider": "...", "modelId": "..."}` | Переключение модели |
| `get_available_models()` | `{"type": "get_available_models"}` | Список моделей |
| `get_session_stats()` | `{"type": "get_session_stats"}` | Токены, стоимость |

### 10.8a Реализовано в Task 05 (2026-07-23)

**PTY Relay (`_stage/relay/pi_relay.py`)**

PI agent требует PTY (pseudo-terminal) — через обычный pipe stdin он не обрабатывает RPC команды (зависает). Поэтому используется Python relay:

```bash
# На Mac:
PYTHONUNBUFFERED=1 python3 _stage/relay/pi_relay.py --port 9900
```

Relay:
- `fork()` → дочерний процесс запускает `pi --mode rpc --no-session` внутри PTY slave (`pty.openpty()`)
- Принимает TCP соединение от PI Link
- Мостит: TCP → PTY master → PI stdin, PI stdout → TCP
- Стрипает ANSI escape sequences из потока (PI в PTY может слать TUI-symbols)

**PI Link (Rust client)**

При подключении автоматически запрашивает `get_state` + `get_available_models`.
Реальные данные о текущей модели и список доступных моделей загружаются в `PiRpcClient`.

Конфигурация через переменные окружения:
- `PI_RPC_HOST` — host relay (default: `192.168.1.2` — Anbernic по USB)
- `PI_RPC_PORT` — порт relay (default: `9900`)

**Текстовый ввод на Mac (fallback)**

На Mac STT (sherpa-onnx) недоступен. При запуске `NewSession > 5s`: VoiceInput показывает текстовое поле для ввода вместо голосового. Пользователь может набрать промпт клавиатурой.

### 10.9 Следующие шаги (implementation plan)

1. Написать Rust JSONL reader (ручной, по `\n`, без readline-подобных библиотек)
2. Реализовать spawn `pi --mode rpc` через `tokio::process::Command` (или через SSH)
3. Написать encoder/decoder для команд и событий
4. Реализовать event loop: stdin write commands → stdout read events → dispatch
5. Маппить events на SessionEvent enum из Task 05
6. Extension UI handling — для Task 06 (AnswerSelector)
