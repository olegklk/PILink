## Notes

**PI Link** — AI coding assistant interface for the Anbernic RG35XX Pro (ROCKNIX).

Connects to a Mac running [PI](https://github.com/anthropics/pi) (Claude Code) agent via a dispatcher relay over the local network. Provides a full conversational UI with markdown rendering, session management, project switching, and model selection — all controlled from the handheld's gamepad.

### Architecture

```
Anbernic (PI Link app) → WiFi/USB → Mac (dispatcher relay :9900) → PI agent (PTY)
```

The app connects to `pi_dispatcher.py` running on the Mac, which manages per-project persistent harnesses. Each harness holds a warm PI agent process — switching projects reattaches to the existing session without cold starts.

### Features

- **Session management** — create, switch, and resume coding sessions
- **Project selector** — auto-discovered from PI agent sessions, with on-screen keyboard for manual entry
- **Model selector** — switch between available AI models on the fly
- **Markdown rendering** — full markdown with syntax highlighting, code blocks, and tables
- **Streaming responses** — real-time token-by-token display as the AI responds
- **Gamepad controls** — full navigation via D-pad, face buttons, and shoulder buttons
- **Voice input** — on-device Russian STT via sherpa-onnx (optional)

## Requirements

- ROCKNIX on Anbernic RG35XX Pro (Allwinner H700, aarch64).
- Mac on the same network running `pi_dispatcher.py` (port 9900).
- WiFi or USB CDC-NCM connection between Anbernic and Mac.

## Controls

| Button | Action |
|----|--------|
| A / Enter | Select / Confirm |
| B / Escape | Back / Quit |
| X | Send message |
| Y / Backspace | Clear (with confirmation) |
| D-Pad Up/Down | Navigate / Scroll |
| L1 | Page Up |
| R1 | Page Down |

## How it works

1. `PI-Link.sh` launches `pi-link.aarch64` under Sway (Wayland) with `gptokeyb` mapping gamepad → keyboard events.
2. The app connects to the dispatcher relay at `PI_RPC_HOST:9900` (Mac's IP, updated at deploy time).
3. On project selection, the app sends `harness_request{cwd}` — dispatcher spawns or reattaches to a persistent PI agent harness.
4. Messages are sent via JSON RPC, responses stream back token-by-token and render as markdown.
