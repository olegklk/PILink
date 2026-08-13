//! Victory feedback — sound + haptics when the agent reaches its final decision.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::platform::{self, Platform};

/// Minimum gap between two victory pulses: prevents `agent_end` arriving
/// right after `agent_settled` from double-firing the chime.
const MIN_INTERVAL: Duration = Duration::from_secs(2);

/// Timestamp of the last victory pulse (used for debouncing).
static LAST_PULSE: Mutex<Option<Instant>> = Mutex::new(None);

/// Bundled victory WAV (relative to this crate's manifest dir).
fn wav_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/victory.wav")
}

/// Candidate locations for the prebuilt Taptic helper:
/// 1. `_stage/victory_tap/victory_tap` — repo-local, built via
///    `swiftc -O _stage/victory_tap/victory_tap.swift -o _stage/victory_tap/victory_tap`
/// 2. bare `victory_tap` — falls back to `PATH` lookup if user installed it.
fn tap_paths() -> Vec<PathBuf> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    vec![
        repo_root.join("_stage/victory_tap/victory_tap"),
        PathBuf::from("victory_tap"),
    ]
}

/// Play the victory feedback. No-op on non-macOS (no `afplay`, no Taptic
/// Engine on the Linux handheld) and debounced to at most one pulse per
/// `MIN_INTERVAL`. Fire-and-forget: never blocks the UI / RPC thread.
pub fn play_victory() {
    if platform::current() != Platform::Mac {
        return;
    }

    // Debounce — rapid successive settled events must not double-chime.
    let now = Instant::now();
    {
        let mut last = LAST_PULSE.lock().unwrap();
        if last.map_or(false, |t| now.duration_since(t) < MIN_INTERVAL) {
            return;
        }
        *last = Some(now);
    }

    // ── Sound: play the bundled victory chime via afplay ───────────────
    let wav = wav_path();
    if wav.exists() {
        let _ = Command::new("afplay").arg(&wav).spawn();
    } else {
        eprintln!("[victory] assets/victory.wav not found — skipping chime");
    }

    // ── Haptics: run the prebuilt Taptic Engine helper ─────────────────
    match tap_paths().into_iter().find(|p| p.exists()) {
        Some(path) => {
            let _ = Command::new(&path).spawn();
        }
        None => {
            eprintln!("[victory] victory_tap helper not found — skipping haptics");
        }
    }
}
