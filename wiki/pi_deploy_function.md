---
title: pi-deploy Function
tags: [deploy, anbernic, usb, wifi]
related: [[system_startup]], [[anbernic_deploy]]
---

# pi-deploy Function — авто-выбор USB/WiFi

> Функция `pi-deploy` автоматизирует cross-compile, загрузку бинаря и порт-файлов на Anbernic,
> с авто-детектом транспорта (USB CDC-NCM → WiFi fallback). В конце запускает dispatcher.

---

## Функция `pi-deploy`

```bash
pi-deploy() {
  local MAC_IP REMOTE TRANSPORT SSH_OPTS BASE
  BASE="/Users/olegkolokolov/Projects/PIAssistent"
  SSH_OPTS="-o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic -o ConnectTimeout=5"
  MAC_IP=$(ipconfig getifaddr en0)

  # Auto-detect transport: USB (CDC-NCM) first, WiFi fallback
  if ping -c 1 -W 1 192.168.44.2 >/dev/null 2>&1; then
    REMOTE="root@192.168.44.2"
    TRANSPORT="USB"
  else
    REMOTE="root@192.168.1.209"
    TRANSPORT="WiFi"
  fi
  echo "Mac IP: $MAC_IP | Transport: $TRANSPORT ($REMOTE)"

  cd "$BASE" || return 1

  # 1. Cross-compile for Anbernic (aarch64)
  cargo zigbuild --release --target aarch64-unknown-linux-gnu --manifest-path stt-comparator/Cargo.toml || return 1

  # 2. Kill old relay on Mac + old app on Anbernic + backup binary
  kill -9 $(lsof -t -i :9900) 2>/dev/null
  ssh $SSH_OPTS $REMOTE "killall pi-link.aarch64 2>/dev/null; cp /roms/ports/pilink/pi-link.aarch64 /roms/ports/pilink/pi-link.aarch64.bak 2>/dev/null"

  # 3. Upload binary + all port files
  scp $SSH_OPTS stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link $REMOTE:/roms/ports/pilink/pi-link.aarch64 || return 1
  scp $SSH_OPTS stt-comparator/port/PI-Link.sh $REMOTE:/roms/ports/PI-Link.sh || return 1
  scp $SSH_OPTS stt-comparator/port/pilink.gptk $REMOTE:/roms/ports/pilink/ || return 1
  scp $SSH_OPTS stt-comparator/port/port.json stt-comparator/port/README.md \
      stt-comparator/port/gameinfo.xml stt-comparator/port/gamelist.xml \
      stt-comparator/port/screenshot.png \
      $REMOTE:/roms/ports/pilink/ || return 1

  # 4. Update IP + cover.png + restart EmulationStation
  ssh $SSH_OPTS $REMOTE "
    # Update PI_RPC_HOST (2 real files, rest are hardlinks; /roms -> /storage/roms)
    OLD=\$(grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
    sed -i \"s/\$OLD/$MAC_IP/\" /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
    chmod +x /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh
    grep 'export PI_RPC_HOST' /storage/roms/ports/PI-Link.sh
    # ES shows cover.png (not screenshot.png) — keep them in sync
    cp /roms/ports/pilink/screenshot.png /roms/ports/pilink/cover.png
    # Restart EmulationStation to pick up updated metadata (сервис называется essway!)
    systemctl restart essway
  "

  # 5. Start TypeScript relay (replaces old Python dispatcher)
  (cd "$BASE/_stage/relay-ts" && bun run src/index.ts --port 9900) > /tmp/dispatcher.log 2>&1 &
  echo "✓ Deployed via $TRANSPORT (Mac IP: $MAC_IP) + TS relay restarted (PID $!)"
}
```

### Что делает `pi-deploy`

1. **Авто-детект транспорта**: `ping 192.168.44.2` → USB (CDC-NCM, `en13`), иначе WiFi (`192.168.1.209`)
2. `MAC_IP=$(ipconfig getifaddr en0)` — узнать Mac IP (для PI-Link.sh)
3. `cargo zigbuild --release --target aarch64-unknown-linux-gnu` — cross-compile
4. `kill -9 $(lsof -t -i :9900)` — убить процесс на порту 9900
5. SSH: `killall pi-link.aarch64` + бэкап бинаря на Anbernic
6. `scp` бинаря + `PI-Link.sh` + `pilink.gptk` на Anbernic
7. SSH: обновить IP в 2 реальных файлах `PI-Link.sh` (остальные — hardlinks) + `chmod +x`
8. Запустить **TypeScript relay** (`relay-ts/src/index.ts`, `/tmp/dispatcher.log`) — dispatcher + harness-ы в одном процессе

> ⚠️ **Устарело (2026-09-15)**: шаг 8 конфликтует с launchd-демоном `com.pilink.daemon`
> (`~/Library/LaunchAgents/com.pilink.daemon.plist`, бинарь `~/.pi-link/daemon/pi-link-daemon --port 9900`).
> Демон перехватывает порт 9900 сразу после kill (launchd рестарит его), bun-релиз падает
> с «Failed to listen at 0.0.0.0» в `/tmp/dispatcher.log` — это **не ошибка деплоя**, релей
> работает через демона. Шаги 1–7 (сборка + scp + IP update) актуальны. Шаг 8 можно
> игнорировать или убрать; перезапуск релея — `launchctl kickstart -k gui/$(id -u)/com.pilink.daemon`.

> ✅ Авто-выбор: USB быстрее и стабильнее WiFi. Если Anbernic подключён по USB — `pi-deploy` использует его автоматически.
> ✅ `pi-deploy` в конце запускает **TypeScript relay** (`relay-ts/src/index.ts`), заменяющий оба Python-скрипта (`pi_dispatcher.py` + `pi_relay.py`).

---

## Альтернатива: деплой по USB (если WiFi недоступен)

```bash
# Подключить Anbernic по USB CDC-NCM, затем:
scp -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic \
    stt-comparator/target/aarch64-unknown-linux-gnu/release/pi-link \
    root@fe80::2%en13:/roms/ports/pilink/pi-link.aarch64
# Или по IPv4: root@192.168.44.2
```

Сборка: ~2.5 мин с нуля, ~10 сек инкрементальная.

---

## Связанные wiki-страницы

- [[system_startup]] — полный runbook запуска системы
- [[anbernic_deploy]] — детали деплоя на Anbernic
- [[device_cheatsheet]] — SSH, переменные окружения, порт-файлы
