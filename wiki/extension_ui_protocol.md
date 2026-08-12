---
title: Extension UI Protocol
tags: [rpc, extension, ui-protocol]
related: [[pi_rpc_protocol]]
---

# Extension UI протокол

Extensions запрашивают user interaction через `extension_ui_request` / `extension_ui_response`.

## Dialog methods (блокирующие, требуют ответа)

| Method | Поля запроса | Поля ответа |
|---|---|---|
| `select` | `title`, `options[]`, `timeout?` | `value` (selected option) |
| `confirm` | `title`, `message`, `timeout?` | `confirmed: true/false` |
| `input` | `title`, `placeholder?` | `value` (entered text) |
| `editor` | `title`, `prefill?` | `value` (edited text) |

## Fire-and-forget (без ответа)

| Method | Поля | Назначение |
|---|---|---|
| `notify` | `message`, `notifyType?` | Уведомление (info/warning/error) |
| `setStatus` | `statusKey`, `statusText?` | Status bar entry |
| `setWidget` | `widgetKey`, `widgetLines[]`, `widgetPlacement?` | Виджет (aboveEditor/belowEditor) |
| `setTitle` | `title` | Terminal title |
| `set_editor_text` | `text` | Текст в input editor |

## Формат запроса/ответа

Request (stdout):
```json
{"type": "extension_ui_request", "id": "uuid-1", "method": "select", "title": "...", "options": ["Allow", "Block"]}
```

Response (stdin):
```json
{"type": "extension_ui_response", "id": "uuid-1", "value": "Allow"}
```

Cancellation:
```json
{"type": "extension_ui_response", "id": "uuid-1", "cancelled": true}
```

## Ограничения в RPC

⚠️ Некоторые `ExtensionUIContext` методы не работают в RPC: `custom()` → undefined,
`setWorkingMessage/setFooter/setHeader` → no-ops, `getEditorText()` → "".

## Связанные wiki-страницы

- [[pi_rpc_protocol]] — полный справочник RPC-протокола
