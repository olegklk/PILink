---
title: Anbernic Troubleshooting
tags: [device, debug, anbernic, troubleshooting]
related: [[device_cheatsheet]], [[session_view_debug]]
---

# Anbernic Troubleshooting

> Диагностика типовых проблем при подключении Anbernic к relay. Быстрый референс: [[device_cheatsheet]].

## Если "Address already in use"

Порт 9900 занят старым процессом relay. Убить его:
```bash
pi-relay-kill
# или вручную:
kill -9 $(lsof -t -i :9900) 2>/dev/null
```

## Anbernic: "PI relay unreachable"

**Причина (в порядке вероятности):**
1. IP Mac изменился (DHCP) — PI-Link.sh содержит старый IP
2. Запущена **старая копия** PI-Link.sh — ES запускает `/roms/ports/PI-Link.sh` (корень!), не подпапку
3. Relay завис (CLOSE_WAIT в lsof) — нужен `pi-relay-kill` и перезапуск

**Решение:** `pi-deploy` (решает все 3 причины)

**Ручное обновление IP** (если Mac DHCP дал новый IP):
```bash
MAC_IP=$(ipconfig getifaddr en0)
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519_anbernic root@192.168.1.209 "
OLD=\$(grep 'export PI_RPC_HOST' /roms/ports/PI-Link.sh | sed 's/.*=\"//;s/\"$//')
for f in /roms/ports/PI-Link.sh /roms/ports/pilink/PI-Link.sh \\
         /storage/roms/ports/PI-Link.sh /storage/roms/ports/pilink/PI-Link.sh \\
         /storage/games-internal/roms/ports/PI-Link.sh \\
         /storage/games-internal/roms/ports/pilink/PI-Link.sh; do
  sed -i \"s/\$OLD/$MAC_IP/\" \$f 2>/dev/null
done
"
```

**Диагностика:**
```bash
# На Mac: проверить relay
lsof -i :9900 -P -n
# Если ESTABLISHED или CLOSE_WAIT — kill + перезапуск

# На Anbernic: проверить что env видит процесс
cat /proc/$(pidof pi-link.aarch64)/environ | tr '\0' '\n' | grep PI_RPC

# Последняя строка лога
ssh ... cat /storage/roms/ports/pilink/log.txt
```

**Совет:** Зарезервируй статический IP для Mac в настройках роутера (DHCP reservation).

Ожидаемый log:
```
[pi-rpc] Connecting to 127.0.0.1:9900…
[pi-rpc] Connected to PI relay at 127.0.0.1:9900
[pi-rpc] Current model: openrouter/qwen/qwen3.7-plus
[pi-rpc] 276 models available
```

## Связанные wiki-страницы

- [[device_cheatsheet]] — быстрый референс: SSH, IP, пути, кнопки
- [[session_view_debug]] — диагностика SessionView, лог-маркеры, failure modes
- [[system_startup]] — запуск dispatcher relay, алиасы
- [[pi_rpc_protocol]] — протокол PI RPC, транспорт
