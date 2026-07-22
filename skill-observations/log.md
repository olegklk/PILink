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
