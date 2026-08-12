---
title: Dispatcher Relay
tags: [startup, dispatcher, relay, control-plane]
related: [[system_startup]], [[pi_rpc_protocol]], [[pi_link_architecture]]
---

# Dispatcher Relay — Control Plane

> Dispatcher (`pi_dispatcher.py`) — единый JSONL control-сервер, управляющий per-project
> persistent harness-ами. App на обеих платформах коннектится к нему на `PI_RPC_HOST:9900`.

---

## Dispatcher relay (control plane) — запуск на Mac

Dispatcher — единый JSONL control-сервер, управляющий per-project persistent harness-ами.
App на обеих платформах коннектится к нему на `PI_RPC_HOST:9900` сразу при старте.
Без dispatcher → app показывает красный баннер «✗ PI dispatcher not running».

**⚠️ Dispatcher обязателен** — если недоступен, app не spawn-ит ничего локально,
а ставит `RpcState::Error("PI dispatcher not running …")`.

### Полная команда

```bash
PYTHONUNBUFFERED=1 python3 /Users/olegkolokolov/Projects/PIAssistent/_stage/relay/pi_dispatcher.py --port 9900
```

Параметры `pi_dispatcher.py` (argparse):

| Флаг | Default | Описание |
|---|---|---|
| `--port` | `9900` (`DEFAULT_PORT`) | Порт dispatcher-а |
| `--bind` | `0.0.0.0` (`DEFAULT_BIND`) | Bind-адрес (0.0.0.0 = виден с Anbernic по WiFi) |

### Что делает dispatcher

- spawn-ит `pi_relay.py --persistent` (по одному harness на проект) при `harness_request{cwd}`
- хранит per-cwd `{port,pid,proc}`, prune-ит dead, на SIGTERM убивает все
- команды: `harness_request`, `harness_stop`, `harness_status`, `harness_list`, `ping`

### Алиас

```bash
alias pi-relay-up='PYTHONUNBUFFERED=1 python3 /Users/olegkolokolov/Projects/PIAssistent/_stage/relay/pi_dispatcher.py --port 9900'
```

> 💡 **Изменено вручную** — раньше `pi-relay-up` запускал `pi_relay.py` (один relay-инстанс).
> Теперь запускает **dispatcher**, который управляет несколькими per-project harness-ами.
> Старый `pi_relay.py` всё ещё доступен как отдельный скрипт (см. [[system_startup#примечания]]).

---

## Типовой порядок запуска системы

1. **Mac:** `pi-relay-up` → dispatcher слушает `0.0.0.0:9900`, логи в терминале
2. **Mac (тест):** `./stt-comparator/target/release/pi-link` → app коннектится к dispatcher на `127.0.0.1:9900`
3. **Anbernic:** запустить PI Link через EmulationStation → app коннектится к dispatcher на `192.168.1.2:9900`
4. Dispatcher spawn-ит persistent harness (`pi_relay.py --persistent`) для выбранного проекта по `harness_request{cwd}`
5. Harness держит живой PI agent (`pi --mode rpc -c`) — переключение проекта = reattach к тёплому harness

---

## Диагностика запуска

- **«✗ PI dispatcher not running»** в app → dispatcher не запущен на Mac: `pi-relay-up`
- **«Address already in use»** → `pi-relay-kill`, затем `pi-relay-up`
- **Anbernic: «PI relay unreachable»** → Mac IP изменился (DHCP) или запущена старая копия PI-Link.sh → `pi-deploy` (или ручное обновление IP, см. [[device_cheatsheet#anbernic-pi-relay-unreachable]])
- Проверить relay на Mac: `lsof -i :9900 -P -n`
- Проверить dispatcher: на Mac отправить `{"cmd":"ping"}` на порт 9900, либо смотреть логи терминала где запущен `pi-relay-up`

---

## Связанные wiki-страницы

- [[system_startup]] — полный runbook запуска системы
- [[pi_rpc_protocol]] — протокол PI → dispatcher → relay
- [[pi_link_architecture]] — архитектура, dispatcher, harness registry
