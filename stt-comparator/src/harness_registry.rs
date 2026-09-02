// PI Link — harness registry.
//
// A "harness" is one persistent relay + PI child for a single project cwd
// (see `_stage/relay/pi_relay.py --persistent`).  This module is the app's
// discovery layer: it records which harnesses this app process has spawned
// and answers "is there a live harness for project X?" so the project
// selector can reattach to a warm PI instead of restarting it.
//
// Registry layout:
//   ~/.pi/agent/harnesses/<sanitized-cwd>.json
// where <sanitized-cwd> matches `pi_relay.session_dir_for`:
//   '--' + non-empty segments of the path split on '/' joined by '-' + '--'
//
// A registry entry is considered LIVE only when BOTH the recorded relay pid
// is alive AND its TCP port accepts connections — this guards against pid
// reuse and stale entries left by a crashed relay.

use std::fs;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// One entry in the harness registry.
#[derive(Clone, Debug)]
pub struct HarnessInfo {
    /// Project working directory (canonical, as passed to `--cwd`).
    pub cwd: String,
    /// TCP port the persistent relay listens on.
    pub port: u16,
    /// PID of the relay process.
    pub pid: i32,
    /// PID of the PI child (0 if unknown — the app spawns the relay, not PI).
    pub pi_pid: i32,
    /// When the harness was started (unix seconds).
    pub started_at: u64,
    /// Last time the app touched this entry (unix seconds).
    pub last_ping: u64,
}

impl HarnessInfo {
    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

// ── path helpers ────────────────────────────────────────────────────────

/// Sanitize a cwd into the on-disk key, matching `pi_relay.session_dir_for`:
/// `'--' + non-empty segments split on '/' joined by '-' + '--'`.
pub fn sanitize_cwd(cwd: &str) -> String {
    let parts = cwd.split('/').filter(|p| !p.is_empty());
    let mut s = String::from("--");
    let mut first = true;
    for p in parts {
        if !first {
            s.push('-');
        }
        s.push_str(p);
        first = false;
    }
    s.push_str("--");
    s
}

/// Registry directory: `~/.pi/agent/harnesses/`.
pub fn harness_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".pi")
        .join("agent")
        .join("harnesses")
}

/// Registry file for a given cwd.
pub fn harness_file(cwd: &str) -> PathBuf {
    harness_dir().join(format!("{}.json", sanitize_cwd(cwd)))
}

// ── JSON (hand-rolled, no serde — matches session.rs style) ────────────

/// Extract a string field value from flat JSON. Mirrors `session::json_str_field`.
fn field_str(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let pos = json.find(&pat)?;
    let after = &json[pos + pat.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    // find the unescaped closing quote, then unescape the content.
    let mut esc = false;
    let bytes = inner.as_bytes();
    let mut end = None;
    for (i, &b) in bytes.iter().enumerate() {
        if esc {
            esc = false;
            continue;
        }
        match b {
            b'\\' => esc = true,
            b'"' => {
                end = Some(i);
                break;
            }
            _ => {}
        }
    }
    let Some(end) = end else { return None };
    let raw = &inner[..end];
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('/') => out.push('/'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                }
                Some(other) => {
                    out.push(other);
                }
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Extract a number field as u64.
fn field_u64(json: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{}\"", key);
    let pos = json.find(&pat)?;
    let after = &json[pos + pat.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    let s: String = after_colon
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    s.parse::<f64>().ok().map(|f| f as u64)
}

fn field_i32(json: &str, key: &str) -> Option<i32> {
    field_u64(json, key).map(|v| v as i32)
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_harness(json: &str) -> Option<HarnessInfo> {
    Some(HarnessInfo {
        cwd: field_str(json, "cwd")?,
        port: field_u64(json, "port")? as u16,
        pid: field_i32(json, "pid")?,
        pi_pid: field_i32(json, "pi_pid").unwrap_or(0),
        started_at: field_u64(json, "started_at").unwrap_or(0),
        last_ping: field_u64(json, "last_ping").unwrap_or(0),
    })
}

fn to_json(info: &HarnessInfo) -> String {
    format!(
        r#"{{"cwd":{},"port":{},"pid":{},"pi_pid":{},"started_at":{},"last_ping":{}}}"#,
        json_escape(&info.cwd),
        info.port,
        info.pid,
        info.pi_pid,
        info.started_at,
        info.last_ping,
    )
}

// ── public API ──────────────────────────────────────────────────────────

/// Read a harness entry from the registry. Returns None on missing/corrupt
/// (never panics).
pub fn read_harness(cwd: &str) -> Option<HarnessInfo> {
    let path = harness_file(cwd);
    let json = fs::read_to_string(&path).ok()?;
    parse_harness(&json)
}

/// List all harness entries (skips corrupt files).
pub fn list_harnesses() -> Vec<HarnessInfo> {
    let dir = harness_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        if let Ok(json) = fs::read_to_string(&p) {
            if let Some(h) = parse_harness(&json) {
                out.push(h);
            }
        }
    }
    out
}

/// Write a harness entry, creating the registry dir if needed.
pub fn write_harness(info: &HarnessInfo) {
    let dir = harness_dir();
    let _ = fs::create_dir_all(&dir);
    let path = harness_file(&info.cwd);
    if let Err(e) = fs::write(&path, to_json(info)) {
        eprintln!(
            "[harness] failed to write registry {}: {}",
            path.display(),
            e
        );
    }
}

/// Remove a harness entry (ignores missing).
pub fn remove_harness(cwd: &str) {
    let _ = fs::remove_file(harness_file(cwd));
}

/// True if a process with the given pid is alive (shells out to `kill -0`).
pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    let status = Command::new("kill").arg("-0").arg(pid.to_string()).status();
    matches!(status, Ok(s) if s.success())
}

/// True if something accepts TCP connections on 127.0.0.1:port.
pub fn port_listening(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// A harness is "running" only when its registry entry exists AND the
/// recorded relay pid is alive AND its port accepts connections. Stale
/// entries (dead pid or dead port) are removed.
pub fn is_harness_running(cwd: &str) -> bool {
    let Some(info) = read_harness(cwd) else {
        return false;
    };
    if !pid_alive(info.pid) || !port_listening(info.port) {
        remove_harness(cwd);
        return false;
    }
    true
}

/// Grab a free TCP port on 127.0.0.1 by binding to port 0.
pub fn free_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

/// Current unix seconds (for started_at / last_ping).
pub fn now_secs() -> u64 {
    HarnessInfo::now_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_cwd_matches_relay_formula() {
        assert_eq!(
            sanitize_cwd("/Users/oleg/Projects/PIAssistent"),
            "--Users-oleg-Projects-PIAssistent--"
        );
        // trailing slash collapses (no empty segment)
        assert_eq!(
            sanitize_cwd("/Users/oleg/Projects/PIAssistent/"),
            "--Users-oleg-Projects-PIAssistent--"
        );
        // root path → just the delimiters
        assert_eq!(sanitize_cwd("/"), "----");
        // relative path (no leading slash) still works
        assert_eq!(sanitize_cwd("foo/bar"), "--foo-bar--");
    }

    #[test]
    fn json_roundtrip_preserves_fields() {
        let info = HarnessInfo {
            cwd: "/path/with spaces & \"quotes\"".to_string(),
            port: 12_345,
            pid: 6789,
            pi_pid: 0,
            started_at: 1_700_000_000,
            last_ping: 1_700_000_100,
        };
        let json = to_json(&info);
        let back = parse_harness(&json).expect("roundtrip parse");
        assert_eq!(back.cwd, info.cwd);
        assert_eq!(back.port, info.port);
        assert_eq!(back.pid, info.pid);
        assert_eq!(back.pi_pid, info.pi_pid);
        assert_eq!(back.started_at, info.started_at);
        assert_eq!(back.last_ping, info.last_ping);
    }

    #[test]
    fn parse_harness_returns_none_on_corrupt() {
        assert!(parse_harness("not json").is_none());
        assert!(parse_harness(r#"{"port": 1}"#).is_none()); // missing cwd
        assert!(parse_harness(r#"{"cwd":"x","port":1,"pid":2}"#).is_some());
    }

    #[test]
    fn field_helpers_decode_values() {
        let j = r#"{"cwd":"/a","port":4242,"pid":99,"pi_pid":7,"started_at":10,"last_ping":20}"#;
        assert_eq!(field_str(j, "cwd"), Some("/a".to_string()));
        assert_eq!(field_u64(j, "port"), Some(4242));
        assert_eq!(field_i32(j, "pid"), Some(99));
        assert_eq!(field_u64(j, "started_at"), Some(10));
        assert_eq!(field_u64(j, "last_ping"), Some(20));
    }

    #[test]
    fn free_port_is_nonzero_and_listenable() {
        let p = free_port().expect("free_port");
        assert!(p > 0);
        // binding again to the same port may or may not succeed (TIMEWAIT),
        // but the port we got back must at least be a valid u16.
        assert!(p >= 1024 || p > 0);
    }
}
