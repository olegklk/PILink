//! Dispatcher service discovery for PI Link.
//!
//! The dispatcher daemon (relay-ts) runs on the Mac. This module lets the app
//! find that daemon's host address on the LAN automatically, so the daemon is
//! reached regardless of the router/subnet the Mac happens to be on — no
//! hardcoded host IP needed. Two mechanisms are tried, in order:
//!
//!   1. mDNS  — resolve `_pilink._tcp.local.` (the daemon advertises it).
//!   2. UDP   — broadcast `PILINK_DISCOVERY_REQ` on port 4900; the daemon
//!              answers `PILINK_DISPATCHER <port>` from its own IP, which the
//!              app learns from the reply's source address.
//!
//! Discovery runs once in a background thread at app startup (so it doesn't
//! block the UI) and the result is cached process-wide. The connection layer
//! prefers the discovered host, falling back to `PI_RPC_HOST` (or the platform
//! default) when no dispatcher is advertising on the network.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// mDNS service type advertised by the dispatcher (RFC 6763 DNS-SD).
const MDNS_SERVICE: &str = "_pilink._tcp.local.";
/// UDP discovery port the daemon listens on.
const DISCOVERY_PORT: u16 = 4900;
/// Magic request payload the app broadcasts.
const REQ_MAGIC: &[u8] = b"PILINK_DISCOVERY_REQ";
/// Magic prefix of the daemon's reply.
const REP_MAGIC: &[u8] = b"PILINK_DISPATCHER";

/// Per-mechanism time budget; the background probe runs both in sequence.
const MDNS_TIMEOUT: Duration = Duration::from_millis(1500);
const UDP_TIMEOUT: Duration = Duration::from_millis(1500);

// ── mDNS discovery ────────────────────────────────────────────────────────

fn discover_mdns(timeout: Duration) -> Option<String> {
    let mdns = mdns_sd::ServiceDaemon::new().ok()?;
    let receiver = match mdns.browse(MDNS_SERVICE) {
        Ok(r) => r,
        Err(_) => {
            let _ = mdns.shutdown();
            return None;
        }
    };

    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            break;
        }
        match receiver.recv_timeout(remain) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                if let Some(addr) = info.get_addresses_v4().into_iter().next() {
                    let ip = addr.to_string();
                    let _ = mdns.shutdown();
                    return Some(ip);
                }
            }
            Ok(_) => {}
            Err(mdns_sd::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let _ = mdns.shutdown();
    None
}

// ── Reverse UDP broadcast discovery ───────────────────────────────────────

/// IPv4 broadcast addresses of the local interfaces that aren't loopback.
/// The daemon may be on any of them, so we probe each.
fn subnet_broadcasts() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let if_addrs::IfAddr::V4(v4) = iface.addr {
                if !v4.ip.is_unspecified() {
                    if let Some(broadcast) = v4.broadcast {
                        out.push(broadcast);
                    }
                }
            }
        }
    }
    out
}

fn discover_udp(timeout: Duration) -> Option<String> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    sock.set_broadcast(true).ok()?;
    sock.set_read_timeout(Some(Duration::from_millis(200)))
        .ok()?;

    let mut targets = vec![Ipv4Addr::BROADCAST];
    targets.extend(subnet_broadcasts());
    let mut seen = Vec::new();
    targets.retain(|t| {
        let dup = seen.contains(t);
        seen.push(*t);
        !dup
    });

    let start = Instant::now();
    loop {
        for tgt in &targets {
            let _ = sock.send_to(REQ_MAGIC, (*tgt, DISCOVERY_PORT));
        }

        let deadline = start + timeout;
        let mut buf = [0u8; 128];
        loop {
            if Instant::now() >= deadline {
                return None;
            }
            match sock.recv_from(&mut buf) {
                Ok((n, src)) if buf[..n].starts_with(REP_MAGIC) => {
                    if src.ip().is_unspecified() || src.ip().is_loopback() {
                        continue;
                    }
                    return Some(src.ip().to_string());
                }
                Ok(_) => continue,
                Err(_) => break, // read timeout — resend to all targets
            }
        }
    }
}

// ── Process-wide cache + background probe ─────────────────────────────────

struct Shared {
    slot: Mutex<Option<Option<String>>>,
    cvar: Condvar,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| Shared {
        slot: Mutex::new(None),
        cvar: Condvar::new(),
    })
}

/// Start background discovery once (idempotent). Call early — e.g. at client
/// construction — so the result is usually ready before the first connect.
pub fn start_background_discovery() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.get().is_some() {
        return;
    }
    STARTED.get_or_init(|| {
        std::thread::spawn(|| {
            let result = discover_mdns(MDNS_TIMEOUT).or_else(|| discover_udp(UDP_TIMEOUT));
            let s = shared();
            let mut slot = s.slot.lock().unwrap();
            *slot = Some(result);
            s.cvar.notify_all();
        });
    });
}

/// Current discovered host if discovery has completed AND found a dispatcher.
/// Non-blocking.
pub fn discovered_host() -> Option<String> {
    let s = shared();
    let slot = s.slot.lock().unwrap();
    (*slot).as_ref().and_then(|r| r.clone())
}

/// Wait (bounded by `wait`) for the background probe to finish and return the
/// discovered host, or `None` if it isn't ready/found. Non-blocking once the
/// background probe has completed.
pub fn await_discovered_host(wait: Duration) -> Option<String> {
    let s = shared();
    let mut slot = s.slot.lock().unwrap();
    let deadline = Instant::now() + wait;
    while slot.is_none() {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            break;
        }
        let (guard, _) = s.cvar.wait_timeout(slot, remain).unwrap();
        slot = guard;
    }
    (*slot).as_ref().and_then(|r| r.clone())
}
