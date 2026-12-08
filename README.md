<div align="center">

# PI Link

[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/License-PolyForm%20Noncommercial%201.0.0-blue.svg)](LICENSE)

**A voice-first interface to the [PI](https://github.com/earendil-works/pi) coding agent — on a handheld game console.**

PI Link turns an Anbernic RG35XX Pro running ROCKNIX Linux into a
portable terminal for your PI agent: talk to it, watch it think, steer it mid-run,
and answer its questions — all from the gamepad.

<img src="stt-comparator/port/screenshot.png" alt="PI Link on Anbernic RG35XX Pro" width="640">

</div>

---

## What is this?

PI Link is a two-part system:

1. **PI Link app** (`stt-comparator/`) — a fullscreen Rust + egui client for the
   handheld. It does streaming speech-to-text (sherpa-onnx), renders the agent
   conversation with markdown and syntax highlighting, and is fully playable with
   the gamepad (including an on-screen EN/RU keyboard).

2. **pi-link-daemon** (`_stage/relay-ts/`) — a TypeScript dispatcher that runs on
   your Mac (or any always-on host). It embeds the [PI SDK](https://github.com/earendil-works/pi)
   (`@earendil-works/pi-coding-agent`), keeps warm per-project agent sessions, and
   exposes them over a JSONL/TCP protocol. No PTY, no subprocesses — in-process
   `AgentSession`s.

The app finds the daemon automatically on the LAN (mDNS `_pilink._tcp.local`,
with a UDP broadcast fallback) — no hardcoded IP needed.

## How it works

```
┌────────────────────────────┐          ┌──────────────────────────────-───┐
│  Anbernic RG35XX Pro       │   TCP    │  Mac (or any host)               │
│  (ROCKNIX Linux)           │ ───────► │  pi-link-daemon  :9900           │
│                            │  JSONL   │    ├─ Dispatcher (control plane) │
│  PI Link app               │ ◄─────── │    └─ Harnesses (per project)    │
│  Rust + egui               │  events  │        │ AgentSession            │
│  voice + gamepad           │          │        ▼                         │
└────────────────────────────┘  mDNS    │  PI SDK → LLM models             │
     discovery (UDP :4900)      find    └─────────────────────────────────-┘
```

Switching projects reattaches to an existing warm session — no cold starts.
Prompts sent while the agent is streaming are queued as follow-ups; you can
steer a run, switch sessions, pick a provider/model, or set per-model thinking
levels without leaving the couch.

## Features

- 🎮 **Full gamepad control** — every screen reachable without a keyboard:
  dashboard, session list, provider/model pickers, text input
- 🎤 **Voice input** — streaming STT via sherpa-onnx (WebSocket), with live
  post-processing: opt-in hotword biasing and abbreviation expansion
- ⌨️ **On-screen keyboard** (EN/RU) — including editing dictated text before send
- 💬 **Sessions** — create, browse, resume; persistent per-project harnesses
- 🧭 **Steering & follow-ups** — check daemon state at send time, queue prompts
  while the agent streams
- ❓ **Answer selector** — fullscreen picker for PI questions
  (`ask_user_question` and other extension-UI requests)
- 📄 **Markdown rendering** — tables, code blocks, syntax highlighting
- 🔊 **Sounds & haptics** — audio feedback and FF_RUMBLE vibration on the device

## Repository layout

```
.
├── stt-comparator/            # PI Link app (Rust + egui)
│   ├── src/
│   │   ├── main.rs            # eframe entry point
│   │   ├── app.rs             # state machine: Dashboard, NewSession,
│   │   │                      #   SessionView, ModelSelector, ProviderSelector,
│   │   │                      #   SessionsView, ProjectSelector, AnswerSelector…
│   │   ├── stt.rs             # sherpa-onnx WebSocket STT engine
│   │   ├── voice_input.rs     # reusable voice input component
│   │   ├── text_processor.rs  # live dictation post-processing
│   │   ├── answer_selector.rs # fullscreen answer to PI questions
│   │   ├── discovery.rs       # mDNS/UDP auto-discovery of the daemon
│   │   ├── on_screen_keyboard.rs
│   │   ├── project_manager.rs
│   │   └── …
│   └── port/                  # port config: launcher, cover,
│                             #   SDL gamecontroller mapping
├── _stage/relay-ts/           # pi-link-daemon (TypeScript, PI SDK)
│   ├── src/index.ts           # dispatcher on :9900
│   ├── src/harness.ts         # per-project AgentSession
│   ├── src/extension_ui.ts    # ask_user_question bridges
│   └── install_daemon.sh      # launchd install (com.pilink.daemon)
├── wiki/                     # agent-maintained knowledge base
├── TASKS/                    # task specs
├── Fonts/  Images/            # assets
├── AGENTS.md                 # agent instructions / repo schema
└── README.md                 # you are here
```

## Requirements

**To build the app**

- Rust toolchain
  - on the host: native build; for the device: `rustup target add aarch64-unknown-linux-gnu`
    and [`cargo-zigbuild`](https://github.com/rust-cross/cargo-zigbuild)
- On the host: [Bun](https://bun.sh) (to run the daemon)

**To run the full system**

- A host machine running the PI agent (e.g. a Mac) with the pi-link-daemon installed
- An Anbernic RG35XX Pro (or any ROCKNIX handheld) — or just run the app on the
  host machine itself

## Building & running

### Host (quick test)

```bash
cargo build --release --manifest-path stt-comparator/Cargo.toml
./stt-comparator/target/release/pi-link
```

### Daemon on the host machine

```bash
cd _stage/relay-ts
bun install
./install_daemon.sh install     # build self-contained binary + install LaunchAgent
./install_daemon.sh status      # com.pilink.daemon state
./install_daemon.sh logs        # tail daemon logs
```

The daemon advertises `_pilink._tcp.local` on the LAN; the app finds it
automatically. For development you can instead run the daemon from source with
`bun run src/index.ts --port 9900`.

### Deploy to the handheld

```bash
# Cross-compile for the device
cd stt-comparator
cargo zigbuild --release --target aarch64-unknown-linux-gnu

# Copy the binary and port config to the device (WiFi or USB)
scp -r target/aarch64-unknown-linux-gnu/release/pi-link \
    port/ root@<device>.local:/storage/roms/ports/pilink/
```

On the device the app is launched via the PortMaster-style port config in
`stt-comparator/port/` (`PI-Link.sh`, `pilink.gptk`, gamecontroller mapping).

## Controls

| Button | Keyboard | Action |
|--------|----------|--------|
| A | Enter | Activate / start–stop STT / select |
| B | Esc | Back / exit app |
| X | X | Send (NewSession) |
| Y | Backspace | Clear (with confirmation) |
| ⇅ / sticks | ↑/↓ | Navigate / scroll |
| L2 / R2 | PgUp | Page up in SessionView |
| L1 / R1 | PgDn | Page down in SessionView |

## Documentation

The `wiki/` directory is a structured knowledge base maintained by the LLM agents
that develop this project (see [`AGENTS.md`](AGENTS.md) for the schema and
[`wiki/index.md`](wiki/index.md) for the navigator). It covers the RPC protocol,
deployment runbook, troubleshooting, and UI component reference in depth.

## License

This project is licensed under the [PolyForm Noncommercial License 1.0.0](LICENSE)
— you may use, modify, and distribute the code for any **noncommercial purpose**
(personal projects, research, study, hobby work), but not for commercial goals
(selling, use in commercial products or services, or any commercial activity).
See the [LICENSE](LICENSE) file for the full text.
