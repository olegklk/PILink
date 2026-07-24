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
