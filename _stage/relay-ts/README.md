# PI Link Relay (TypeScript SDK)

Drop-in replacement for `pi_relay.py` + `pi_dispatcher.py` using the PI SDK (`@earendil-works/pi-coding-agent`).

## What Changed

| Before (Python) | After (TypeScript) |
|---|---|
| `pi_dispatcher.py` — control plane on port 9900 | `src/index.ts` — same role |
| `pi_relay.py` — PTY bridge per project | `src/harness.ts` — in-process AgentSession |
| PTY + subprocess + JSONL over stdin/stdout | SDK `createAgentSession()` — no PTY, no subprocess |
| ~850 lines Python | ~500 lines TypeScript |
| `BlockingIOError` bugs (fixed 3 times) | No non-blocking socket bridge — no bug class |

## Architecture

```
Anbernic ──TCP──► Dispatcher (port 9900)
  │                  │
  │  harness_request │  → creates Harness (AgentSession + TCP server on dynamic port)
  │  ◄── port N      │
  │                  │
  └──TCP──► Harness (port N)
               │
               ├─ AgentSession (in-process PI agent)
               ├─ SessionManager (native .jsonl access)
               └─ ModelRuntime (model registry)
```

## Quick Start

```bash
cd _stage/relay-ts

# Install dependencies (first time)
bun install

# Start (replaces pi-relay-up / python3 pi_dispatcher.py)
bun run src/index.ts --port 9900

# Dev mode (auto-reload on changes)
bun run --watch src/index.ts
```

## Protocol Compatibility

100% compatible with the Rust `PiRpcClient`. Same commands, same events, same JSONL format.

### Dispatcher commands (port 9900)

| Command | Response |
|---|---|
| `{"type":"ping"}` | `{"type":"pong"}` |
| `{"type":"harness_request","cwd":"..."}` | `{"type":"harness_info","port":N,...}` |
| `{"type":"harness_stop","cwd":"..."}` | `{"type":"ack","cmd":"harness_stop",...}` |
| `{"type":"harness_list"}` | `{"type":"harness_list","entries":[...]}` |
| `{"type":"path_validate","path":"..."}` | `{"type":"path_valid","exists":true/false}` |
| `{"type":"project_dirs"}` | `{"type":"project_dirs","dirs":[...]}` |

### RPC commands (harness port)

All standard PI RPC commands: `get_state`, `get_available_models`, `prompt`, `follow_up`, `steer`, `set_model`, `cycle_thinking_level`, `get_messages`, `session_messages`, `abort`, etc.

## Requirements

- Bun (or Node.js v23+ with TypeScript support)
- `@earendil-works/pi-coding-agent` (installed via `bun install`)

## Files

```
src/
├── index.ts     — Dispatcher TCP server (port 9900)
├── harness.ts   — Per-project AgentSession + TCP server
└── types.ts     — Protocol type definitions
```

## Daemon (launchd)

Compile to a single self-contained binary and register as a LaunchAgent that
starts at login and waits for the Rust app on port 9900:

```bash
./install_daemon.sh install      # build + install + start LaunchAgent (com.pilink.daemon)
./install_daemon.sh status       # launchd state
./install_daemon.sh restart      # stop + start
./install_daemon.sh uninstall    # stop + remove LaunchAgent (binary kept)
./install_daemon.sh logs         # tail daemon log
```

- Builds `bin/pi-link-daemon` via `bun build --compile` (no Bun runtime needed at runtime).
- Installs binary to `~/.pi-link/daemon/` and plist to `~/Library/LaunchAgents/`.
- `KeepAlive` auto-restarts the daemon if it crashes; `RunAtLoad` starts it at login.
- For development, run in-process instead: `bun run src/index.ts --port 9900`.
