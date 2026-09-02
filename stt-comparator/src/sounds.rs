//! Sounds & haptics — every audio/tactile feedback in one place.
//!
//! Current feedbacks:
//!   * `play_victory()`  — short victory chime (WAV) + rumble pulse, fired
//!     when the agent reaches its final decision (see `session.rs`).
//!
//! Platform matrix:
//!   * **Mac**     — sound via `afplay`; no haptics (Taptic Engine on the
//!     Mac was explicitly *not* wanted — haptics belong to the handheld).
//!   * **Anbernic** — sound via `aplay`/`paplay` (best effort); haptics via
//!     the device's rumble motor, exposed by the Rocknix joypad driver as an
//!     evdev force-feedback device ("H700 Gamepad", FF_RUMBLE). Access is
//!     plain Linux `ioctl`s via the `libc` crate.

use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::platform::{self, Platform};

// Bundled WAV asset (embedded into the binary — no filesystem dependency).
const VICTORY_WAV: &[u8] = include_bytes!("../assets/victory.wav");

/// Minimum gap between two victory pulses: prevents `agent_end` arriving
/// right after `agent_settled` from double-firing the chime.
const MIN_INTERVAL: Duration = Duration::from_secs(2);

/// Timestamp of the last victory pulse (used for debouncing).
static LAST_PULSE: Mutex<Option<Instant>> = Mutex::new(None);

// ── Generic helpers ─────────────────────────────────────────────────────

/// Write a bundled WAV to a temp file so a system player can stream it.
fn wav_to_temp(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let path = std::env::temp_dir().join(format!("pilink-{name}"));
    std::fs::File::create(&path)
        .ok()
        .and_then(|mut f| f.write_all(bytes).ok())
        .map(|_| path)
}

fn which(bin: &str) -> bool {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .any(|dir| std::path::Path::new(dir).join(bin).exists())
}

/// Play a WAV through the platform's default system player.
/// Fire-and-forget: never blocks the UI / RPC thread.
fn play_wav(name: &str, bytes: &[u8]) {
    let Some(path) = wav_to_temp(name, bytes) else {
        eprintln!("[sounds] failed to write temp wav for {name}");
        return;
    };
    let result = match platform::current() {
        Platform::Mac => Command::new("afplay").arg(&path).spawn(),
        Platform::Anbernic => {
            // Rocknix ships PipeWire; try the ALSA front-end first, then
            // the Pulse-compat one. If neither exists — skip silently.
            let player = if which("aplay") {
                "aplay"
            } else if which("paplay") {
                "paplay"
            } else {
                eprintln!("[sounds] no aplay/paplay on device — skipping sound");
                return;
            };
            // Self-heal: the PipeWire default sink can be left MUTED
            // (volume-down hotkey / quick menu), which silently kills the
            // victory chime while haptics still work. Unmute it before
            // playing — one `sh -c` keeps this fire-and-forget.
            let quiet = if player == "aplay" { " -q" } else { "" };
            let script = format!(
                "wpctl set-mute @DEFAULT_AUDIO_SINK@ 0 2>/dev/null; exec \"$1\"{quiet} \"$2\""
            );
            Command::new("sh")
                .arg("-c")
                .arg(script)
                .arg("sh") // $0
                .arg(player) // $1
                .arg(path) // $2
                .spawn()
        }
    };
    if let Err(e) = result {
        eprintln!("[sounds] failed to spawn player: {e}");
    }
}

// ── Haptics (Anbernic rumble motor, evdev FF_RUMBLE) ───────────────────

#[cfg(target_os = "linux")]
mod rumble {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::path::Path;
    use std::time::Duration;

    // ioctl request codes (linux/input.h macros, computed for our sizes):
    //   _IOR('E', 0x02, sizeof(struct input_id))     — EVIOCGID
    //   _IOR('E', 0x06, 256)                        — EVIOCGNAME(256)
    //   _IOW('E', 0x80, sizeof(struct ff_effect))   — EVIOCSFF
    //   _IOW('E', 0x81, sizeof(int))                — EVIOCRMFF
    const EVIOCGID: u64 = 0x8008_4502;
    const EVIOCGNAME: u64 = 0x8100_4506;
    const EVIOCSFF: u64 = 0x4030_4580;
    const EVIOCRMFF: u64 = 0x4004_4581;

    const EV_FF: u16 = 0x15;
    const FF_RUMBLE: u16 = 0x50;

    /// The Rocknix H700 joypad driver advertises itself with this ID
    /// (`rocknix-singleadc-joypad`, "H700 Gamepad").
    const H700_VENDOR: u16 = 0x484B;
    const H700_PRODUCT: u16 = 0x14DF;

    /// `struct input_id` from linux/input.h.
    #[repr(C)]
    struct InputId {
        bustype: u16,
        vendor: u16,
        product: u16,
        version: u16,
    }

    /// `struct ff_effect` — we only touch the fields we need; the rest of
    /// the union is padding. Layout verified against linux/input.h (48 B).
    #[repr(C)]
    #[allow(dead_code)]
    struct FfEffect {
        kind: u16, // type
        id: i16,
        direction: u16,
        trigger_button: u16,
        trigger_interval: u16,
        replay_length: u16,
        replay_delay: u16,
        // union { ... struct ff_rumble_effect rumble; ... }
        strong_magnitude: u16,
        weak_magnitude: u16,
        _pad: [u8; 28],
    }

    /// `struct input_event` from linux/input.h (value + code + type + pad).
    #[repr(C)]
    struct InputEvent {
        time_sec: i64,
        time_usec: i64,
        kind: u16, // type
        code: u16,
        value: i32,
    }

    unsafe fn ioctl<T>(fd: i32, req: u64, arg: *mut T) -> io::Result<()> {
        let rc = libc::ioctl(fd, req as libc::c_ulong, arg);
        if rc < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Find the rumble-capable evdev device. Prefer the Rocknix H700
    /// joypad by its vendor/product ID; fall back to any device whose name
    /// mentions "Gamepad".
    pub(crate) fn find_device() -> Option<String> {
        for i in 0..32 {
            let path = format!("/dev/input/event{i}");
            if !Path::new(&path).exists() {
                break; // input devices are numbered contiguously from 0
            }
            let Ok(file) = File::open(&path) else {
                continue;
            };
            let fd = file.as_raw_fd();
            let mut id = InputId {
                bustype: 0,
                vendor: 0,
                product: 0,
                version: 0,
            };
            let name_ok = unsafe {
                let mut name = [0u8; 256];
                let n = libc::ioctl(fd, EVIOCGNAME as libc::c_ulong, name.as_mut_ptr());
                n > 0
                    && String::from_utf8_lossy(&name[..n as usize])
                        .to_lowercase()
                        .contains("gamepad")
            };
            let id_ok = unsafe { ioctl(fd, EVIOCGID, &mut id).is_ok() }
                && id.vendor == H700_VENDOR
                && id.product == H700_PRODUCT;
            if id_ok || name_ok {
                return Some(path);
            }
        }
        None
    }

    /// One short rumble pulse at `magnitude` (0..=0xFFFF) for `ms`.
    /// Uploads an FF_RUMBLE effect, starts it with an EV_FF event, sleeps,
    /// then stops and removes the effect.
    pub(crate) fn pulse(fd: i32, magnitude: u16, ms: u64) {
        unsafe {
            let mut fx = FfEffect {
                kind: FF_RUMBLE,
                id: -1,
                direction: 0,
                trigger_button: 0,
                trigger_interval: 0,
                replay_length: 0,
                replay_delay: 0,
                strong_magnitude: magnitude,
                weak_magnitude: magnitude,
                _pad: [0; 28],
            };
            if ioctl(fd, EVIOCSFF, &mut fx).is_err() {
                return;
            }
            let ev = InputEvent {
                time_sec: 0,
                time_usec: 0,
                kind: EV_FF,
                code: fx.id as u16,
                value: 1,
            };
            let ev_bytes = std::slice::from_raw_parts(
                (&ev as *const InputEvent) as *const u8,
                std::mem::size_of::<InputEvent>(),
            );
            let n = libc::write(fd, ev_bytes.as_ptr() as *const libc::c_void, ev_bytes.len());
            if n != ev_bytes.len() as isize {
                return;
            }
            std::thread::sleep(Duration::from_millis(ms));
            // Stop (value 0) then remove the effect.
            let ev_stop = InputEvent {
                time_sec: 0,
                time_usec: 0,
                kind: EV_FF,
                code: fx.id as u16,
                value: 0,
            };
            let stop_bytes = std::slice::from_raw_parts(
                (&ev_stop as *const InputEvent) as *const u8,
                std::mem::size_of::<InputEvent>(),
            );
            let _ = libc::write(
                fd,
                stop_bytes.as_ptr() as *const libc::c_void,
                stop_bytes.len(),
            );
            let _ = libc::ioctl(fd, EVIOCRMFF as libc::c_ulong, &fx.id);
        }
    }
}

/// Fire the Anbernic rumble motor (two quick pulses — a little "ta-dah!").
/// No-op on Mac, and on Linux machines without a FF-capable joypad.
fn trigger_haptic() {
    #[cfg(target_os = "linux")]
    {
        if platform::current() != Platform::Anbernic {
            return;
        }
        let Some(dev) = rumble::find_device() else {
            eprintln!("[sounds] no rumble device found — skipping haptics");
            return;
        };
        std::thread::spawn(move || {
            if let Ok(file) = std::fs::OpenOptions::new()
                .read(true)
                .write(true) // FF ioctls (EVIOCSFF) require write access
                .open(&dev)
            {
                let fd = file.as_raw_fd();
                rumble::pulse(fd, 0xFFFF, 160); // strong
                std::thread::sleep(Duration::from_millis(80));
                rumble::pulse(fd, 0xFFFF, 120); // short follow-up
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = platform::current();
    }
}

// ── Public API ──────────────────────────────────────────────────────────

/// Victory feedback for the agent's final decision. Debounced to at most
/// one pulse per `MIN_INTERVAL`; fire-and-forget on both sound and haptics.
pub fn play_victory() {
    // Debounce — rapid successive settled events must not double-chime.
    let now = Instant::now();
    {
        let mut last = LAST_PULSE.lock().unwrap();
        if last.map_or(false, |t| now.duration_since(t) < MIN_INTERVAL) {
            return;
        }
        *last = Some(now);
    }

    play_wav("victory.wav", VICTORY_WAV);
    trigger_haptic();
}
