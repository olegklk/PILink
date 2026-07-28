// PI Link — platform detection for key-binding / hint-bar variations.
//
// The app runs on two targets:
//   * **Mac**       — desktop testing target (macOS).
//   * **Anbernic**  — the handheld device (Linux aarch64, ROCKNIX).
//
// Detection priority:
//   1. `PI_LINK_PLATFORM` env var (`mac` / `anbernic`) — runtime override,
//      useful for testing either binding on either machine.
//   2. Build-time `cfg`: `linux + aarch64` ⇒ Anbernic, anything else ⇒ Mac.
//
// The platform only affects *display* of hint-bar key labels and which
// extra keys (Q/Z vs PageUp/PageDown) trigger page navigation.  The actual
// navigation logic is identical on both platforms.

/// The two supported runtime platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// macOS desktop — used for local testing.
    Mac,
    /// Anbernic handheld — the production target.
    Anbernic,
}

/// Currently active platform.
pub fn current() -> Platform {
    match std::env::var("PI_LINK_PLATFORM").ok().as_deref() {
        Some("anbernic") => Platform::Anbernic,
        Some("mac") => Platform::Mac,
        _ => default_platform(),
    }
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn default_platform() -> Platform {
    Platform::Anbernic
}

#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
fn default_platform() -> Platform {
    Platform::Mac
}

// ── RPC connection defaults per platform ──────────────────────────────
//
// On Mac the relay runs locally on loopback.  On Anbernic it runs on the
// Mac's LAN IP.  `PI_RPC_HOST` / `PI_RPC_PORT` env vars always win.

impl Platform {
    /// Default relay host when `PI_RPC_HOST` is not set.
    pub fn default_rpc_host(self) -> &'static str {
        match self {
            Platform::Mac => "127.0.0.1",
            Platform::Anbernic => "192.168.1.2",
        }
    }

    /// Default relay port when `PI_RPC_PORT` is not set.
    pub fn default_rpc_port(self) -> u16 {
        9900
    }
}
