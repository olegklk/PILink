---
title: Thinking Level Commands
tags: [rpc, thinking, protocol]
related: [[pi_rpc_protocol]]
---

# Thinking Level

Команды управления thinking level — степенью "размышления" модели перед ответом.

## Команды

| Команда | Поля | Назначение |
|---|---|---|
| `set_thinking_level` | `level` | Установить конкретный уровень |
| `cycle_thinking_level` | — | Переключить на следующий доступный уровень |
| `get_available_thinking_levels` | — | Список уровней для текущей модели |

## Уровни

`"off"`, `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`

`"xhigh"` и `"max"` доступны только для поддерживающих моделей (напр. GPT-5.6).

## Примеры

**`set_thinking_level`**:
```json
{"type": "set_thinking_level", "level": "high"}
```

**`cycle_thinking_level`** — циклически переключает через доступные уровни:
```json
{"type": "cycle_thinking_level"}
```
Ответ:
```json
{
  "type": "response",
  "command": "cycle_thinking_level",
  "success": true,
  "data": {"level": "high"}
}
```
Если модель не поддерживает thinking → `data: null`.

**`get_available_thinking_levels`**:
```json
{"type": "get_available_thinking_levels"}
```
Ответ:
```json
{
  "data": {"levels": ["off", "minimal", "low", "medium", "high"]}
}
```
Для модели без reasoning → `["off"]`.

## Обнoвление в PiRpcClient

Thinking level обновляется из:
- `get_state` response (поле `data.thinkingLevel`) — при handshake и смене модели
- `cycle_thinking_level` response (поле `data.level`) — после цикла

## Связанные wiki-страницы

- [[pi_rpc_protocol]] — полный справочник RPC-протокола
