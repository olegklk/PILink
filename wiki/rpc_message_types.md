---
title: RPC Message Types
tags: [rpc, protocol, messages]
related: [[pi_rpc_protocol]], [[rpc_client_implementation]]
---

# Типы сообщений RPC

JSON-структуры сообщений в PI RPC протоколе.

## UserMessage
```json
{"role": "user", "content": "Hello!", "timestamp": 1733234567890, "attachments": []}
```

## AssistantMessage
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

Stop reasons: `"stop"`, `"length"`, `"toolUse"`, `"error"`, `"aborted"`

## ToolResultMessage
```json
{
  "role": "toolResult",
  "toolCallId": "call_123",
  "toolName": "bash",
  "content": [{"type": "text", "text": "..."}],
  "isError": false
}
```

## BashExecutionMessage
```json
{
  "role": "bashExecution",
  "command": "ls -la",
  "output": "total 48\n...",
  "exitCode": 0,
  "cancelled": false,
  "truncated": false
}
```

## Model object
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

## Связанные wiki-страницы

- [[pi_rpc_protocol]] — полный справочник RPC-протокола
- [[rpc_client_implementation]] — реализация PiRpcClient
