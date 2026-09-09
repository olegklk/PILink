# Skill Observation Log

Observations captured during task-oriented work. Each entry identifies a
potential skill improvement or new skill opportunity.

**Status key:** OPEN = not yet actioned | ACTIONED = skill updated/created |
DECLINED = user decided not to pursue

---

## 2026-07-23 — PI Link application modernization

### Observation 1: Multi-state egui app architecture with shared widgets
**Status:** OPEN
**Date:** 2026-07-23
**Session context:** Major rewrite of PI Link (Rust+egui) for Anbernic — adding dashboard, multiple modes, reusable voice input widget
**Skill:** No existing skill
**Type:** internal
**Phase/Area:** Architecture — Rust+egui app state machine with focus navigation

**Issue:** The current PI Link app is monolithic (single main.rs, 551 lines, all logic in one App struct). Moving to a multi-mode application (Dashboard, NewSession, SessionView, ModelSelector, AnswerSelector) with shared widgets (voice input) requires careful state management. The key challenge: egui is immediate-mode, so state must be explicitly managed; focus navigation (d-pad/joystick) doesn't exist in egui natively — needs custom implementation.

**Suggested improvement:** Create a clean module structure: `app.rs` (state machine), `stt.rs` (STT engine), `voice_input.rs` (reusable widget), `dashboard.rs` (navigation/focus), `session.rs` (types + RPC stub), `theme.rs` (colors). Use an enum `Mode` to drive rendering. Keep voice input as an extracted component that owns its STT lifecycle.

**Principle:** When growing an immediate-mode UI app from single-screen to multi-screen, extract shared stateful components (stt engine, voice input) early into their own types that can be embedded in any mode. This prevents combinatorial state explosion.

### Observation 001: Reduce inline code noise in responses

**Date:** 2026-08-01
**Session context:** Adding message type rendering to SessionView
**Skill:** agent communication style (not yet a skill — behavioral pattern)
**Type:** internal
**Phase/Area:** Response formatting

**Issue:** User flagged that wrapping identifiers like paragraph_text in backticks when they're already visually highlighted (color, monospace, or contextually clear) adds visual noise without improving readability.

**Suggested improvement:** Drop backtick wrapping around code identifiers when they already appear visually distinct (e.g., inline in a sentence about code, or where the reader knows it's a code term). Use bare formatting — the context makes the meaning clear.

**Principle:** When a token is already visually differentiated by surrounding context or formatting, adding another layer of delimiters (backticks, quotes) is noise, not clarity. Reserve explicit markup for when it actually disambiguates.


## 2026-08-13 — Anbernic ops: no-sound debug + deploy over running binary

### Observation 2: Decompose feedback failures by subsystem; atomic mv for running ELF deploys
**Status:** OPEN
**Date:** 2026-08-13
**Session context:** Victory feedback on Anbernic: vibration (evdev FF_RUMBLE) fired but no sound. Root cause: PipeWire sink MUTED. Also: scp onto the running binary failed with "dest open: Failure".
**Skill:** New skill candidate: anbernic-ops (internal)
**Type:** internal
**Phase/Area:** Device debugging & deployment

**Issue:** Two traps hit during one fix:
1. Partial feedback failure (haptics OK, sound silent) was caused by a session-level PipeWire sink MUTE (`wpctl status` → `[vol: 0.75 MUTED]`). ALSA mixer was fine; nothing persisted it — transient hotkey/quick-menu state. The app now self-heals via `wpctl set-mute @DEFAULT_AUDIO_SINK@ 0` before playback.
2. `scp` onto the currently-executing `pi-link.aarch64` failed with "dest open: Failure" (OpenSSH sftp tries to open/truncate the inode, which is disallowed for a running ELF on this setup). Backup `cp` in the same directory worked, masking the cause.

**Suggested improvement:** For the anbernic-ops skill: (a) feedback debugging checklist — when one channel of an effect works and another doesn't, enumerate independent subsystems (evdev FF / PipeWire sink mute / ALSA mixer state / player presence) and probe each in order; (b) deploy rule — never scp directly onto a possibly-executing binary; upload to /tmp then `mv` (rename) into place, keep `.bak` and the running inode as `.running` for rollback.

**Principle:** When a composite effect fails partially, map each output channel to its independent subsystem and query them separately (cheap, targeted probes beat reading configs). For file replacement on a live host, rename-scheduling beats truncate-in-place: rename is atomic and never fails on an open/executing inode.

**Reference file:** wiki/sounds.md (fix + diagnosis), wiki/log.md (2026-08-13 entry)

### Observation 3: Feature-request screenshots double as pixel-level spec — but data provenance matters more than styling
**Date:** 2026-09-09
**Session context:** Implementing question rendering (ask_user_question) in PI Link from a screenshot of the original pi client TUI
**Skill:** New skill candidate: feature-port-from-reference (internal)
**Type:** internal
**Phase/Area:** Translating reference-UI screenshots into implementation

**Issue:** User provided a screenshot of the reference UI ("вот так это выглядит в оригинальном PI клиенте") plus a one-line note that the question came via ask_user_question. The obvious reading — "copy the styling" — undersells the screenshot: colors/заголовки also encode DATA SHAPE (numbered options "N. Label — desc", sentinel row, preview block, cursor glyph). But the bigger miss risk was treating it as pure frontend work: the pipeline upstream (extension → relay uiContext → transport → client parse → response echo) was broken in two places, which no amount of styling would have fixed.

**Suggested improvement:** When porting a screen from a reference implementation: (1) trace the full data path first and verify the payload actually arrives (wire the bridge, smoke-test the frames) before writing any renderer; (2) extract the reference's underlying renderer/serializer source (here: the extension's rpc-fallback.ts) to learn the exact wire format (verbatim echo requirement, em-dash separators, localized sentinel labels) instead of guessing from pixels; (3) only then style, adapting the reference palette to the target theme.

**Principle:** A reference screenshot is a contract for both data and visuals. Reverse-engineer the data contract from the reference implementation's source, prove the pipeline end-to-end with a smoke test, and treat styling as the last, cheapest step.

### Observation 4: Distinguish pre-session dirty tree state before committing new work
**Date:** 2026-09-09
**Session context:** Committing AnswerSelector feature when the working tree already contained an unrelated uncommitted feature (STT hotwords, OSK cursor fix) interleaved in the same files
**Skill:** New skill candidate: git-hygiene-agent-sessions (internal)
**Type:** internal
**Phase/Area:** Multi-session git workflow

**Issue:** The working tree had uncommitted changes from a previous session mixed with the new feature's edits in the same files (app.rs, main.rs). A single naive commit would have merged two features into one commit, violating the project's one-feature-per-commit convention.

**Suggested improvement:** At session start (before editing), snapshot `git status --short` and `git diff --stat` to know which modifications are not yours. Before committing, split via `git apply --cached` on selected hunks (extract foreign hunks into a patch, stage them, commit as feature #1; then commit your work as feature #2). Costs ~10 minutes, preserves clean history.

**Principle:** An agent session inherits the repo's dirty state. Identify which changes are pre-existing before the first edit, and plan the commit boundary at that moment — not when commit time forces an all-or-nothing choice.
