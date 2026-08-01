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

