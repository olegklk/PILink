// PI Link — STT engine (sherpa-onnx streaming WebSocket + ALSA capture).
//
// Manages the sherpa-onnx-online-websocket-server lifecycle, arecord
// capture, and streaming recognition.  Used by the VoiceInput component.
//
// The server process is a GLOBAL SINGLETON: spawned once on first use and
// kept alive for the entire app lifetime.  This avoids the ~40 s model
// reload penalty every time the user opens a voice input screen.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub const SHERPA_ROOT: &str = "/storage/sherpa-onnx";
pub const BIN_WS: &str =
    "/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-online-websocket-server";
pub const ARECORD_DEV: &str = "plughw:1,0";
pub const CHUNK_SAMPLES: usize = 8000;
pub const SERVER_PORT: u16 = 6001;
pub const MODEL_DIR: &str = "sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16";

pub fn model_encoder() -> String {
    format!("{}/{}/encoder.int8.onnx", SHERPA_ROOT, MODEL_DIR)
}
pub fn model_decoder() -> String {
    format!("{}/{}/decoder.onnx", SHERPA_ROOT, MODEL_DIR)
}
pub fn model_joiner() -> String {
    format!("{}/{}/joiner.int8.onnx", SHERPA_ROOT, MODEL_DIR)
}
pub fn model_tokens() -> String {
    format!("{}/{}/tokens.txt", SHERPA_ROOT, MODEL_DIR)
}

// ── phase ───────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum SttPhase {
    Loading,
    Ready,
    Listening,
    Done,
    Failed(String),
}

// ── stream state (shared between threads) ───────────────────────────────

pub struct StreamState {
    pub partial: String,
    pub final_segments: String,
    pub last_segment: i64,
    pub error: Option<String>,
    pub samples_sent: u64,
    pub started_at: Option<Instant>,
    pub finished_at: Option<Instant>,
}

impl StreamState {
    pub fn new() -> Self {
        Self {
            partial: String::new(),
            final_segments: String::new(),
            last_segment: -1,
            error: None,
            samples_sent: 0,
            started_at: None,
            finished_at: None,
        }
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.samples_sent as f32 / 16000.0
    }

    pub fn full_text(&self) -> String {
        let mut t = self.final_segments.clone();
        if !self.partial.is_empty() {
            if !t.is_empty() && !t.ends_with(' ') {
                t.push(' ');
            }
            t.push_str(&self.partial);
        }
        t
    }

    pub fn clear(&mut self) {
        self.partial.clear();
        self.final_segments.clear();
        self.last_segment = -1;
        self.error = None;
        self.samples_sent = 0;
        self.started_at = None;
        self.finished_at = None;
    }
}

// ── global server singleton ────────────────────────────────────────────

/// Tracks the global server lifecycle.
enum ServerState {
    /// Never spawned (or respawn not yet attempted).
    NotSpawned,
    /// Process is alive (or believed to be).
    Running(std::process::Child),
    /// Spawn attempted but failed — do not retry.
    Failed(String),
}

static STT_SERVER: OnceLock<Mutex<ServerState>> = OnceLock::new();

fn spawn_server_process() -> ServerState {
    let log_path = "/tmp/pilink_ws_server.log";
    let mut args: Vec<String> = vec![
        format!("--port={}", SERVER_PORT),
        "--num-work-threads=2".into(),
        format!("--tokens={}", model_tokens()),
        format!("--encoder={}", model_encoder()),
        format!("--decoder={}", model_decoder()),
        format!("--joiner={}", model_joiner()),
        "--max-batch-size=2".into(),
        "--loop-interval-ms=10".into(),
        format!("--log-file={}", log_path),
    ];
    // Hotwords (contextual biasing из Verba): ASR biases к произношениям
    // аббревиатур. ВЫКЛ по умолчанию — modified_beam_search в ~2-3 раза
    // медленнее greedy на слабом CPU Anbernic. Включать: PILINK_HOTWORDS=1.
    // Если сервер не знает флагов (старый бинарник) — упадёт при старте,
    // STT перейдёт в Failed; снимите переменную окружения.
    if std::env::var("PILINK_HOTWORDS").map(|v| v != "0").unwrap_or(false) {
        const HW_PATH: &str = "/tmp/pilink_hotwords.txt";
        match crate::abbreviations::write_hotwords_file(HW_PATH) {
            Ok(()) => {
                args.push("--decoding-method=modified_beam_search".into());
                args.push(format!("--hotwords-file={HW_PATH}"));
                args.push("--hotwords-score=2.0".into());
                args.push("--modeling-unit=bpe".into());
                args.push(format!("--bpe-vocab={}", model_tokens()));
                eprintln!("[STT] hotwords включены: {HW_PATH} (modified_beam_search)");
            }
            Err(e) => {
                eprintln!("[STT] hotwords отключены: {e}");
            }
        }
    }
    match Command::new(BIN_WS)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => ServerState::Running(child),
        Err(e) => {
            eprintln!("[STT] failed to spawn server: {e}");
            ServerState::Failed(e.to_string())
        }
    }
}

/// Result of checking the global server state.
enum ServerStatus {
    /// TCP port is open — server is ready to accept connections.
    Ready,
    /// Process spawned (or not yet spawned) — still starting up.
    Starting,
    /// Permanent failure (binary not found, spawn failed, process died).
    /// Contains the error message.  Caller should transition to SttPhase::Failed.
    Failed(String),
}

/// Ensure the sherpa-onnx server process is spawned.  Non-blocking:
/// spawns on first call, then just verifies the process is alive.
/// Returns a `ServerStatus` that distinguishes "still starting" from
/// "permanently failed" so callers can react accordingly.
fn ensure_server() -> ServerStatus {
    let cell = STT_SERVER.get_or_init(|| Mutex::new(ServerState::NotSpawned));
    let mut guard = cell.lock().unwrap();

    match &mut *guard {
        ServerState::Running(child) => {
            // Check if the process is still alive.
            match child.try_wait() {
                Ok(Some(status)) => {
                    eprintln!("[STT] server process exited ({status}), respawning");
                    *guard = spawn_server_process();
                }
                Ok(None) => { /* still running */ }
                Err(e) => {
                    eprintln!("[STT] try_wait error: {e}, respawning");
                    *guard = spawn_server_process();
                }
            }
            // If respawn happened, guard is now a new state — re-check.
            match &*guard {
                ServerState::Running(_) => {
                    if TcpStream::connect_timeout(
                        &format!("127.0.0.1:{}", SERVER_PORT).parse().unwrap(),
                        Duration::from_millis(100),
                    )
                    .is_ok()
                    {
                        ServerStatus::Ready
                    } else {
                        ServerStatus::Starting
                    }
                }
                ServerState::Failed(e) => ServerStatus::Failed(e.clone()),
                ServerState::NotSpawned => ServerStatus::Starting,
            }
        }
        ServerState::Failed(e) => {
            // Already failed — do not retry, propagate the error.
            ServerStatus::Failed(e.clone())
        }
        ServerState::NotSpawned => {
            eprintln!("[STT] spawning server (first use)");
            *guard = spawn_server_process();
            match &*guard {
                ServerState::Running(_) => ServerStatus::Starting,
                ServerState::Failed(e) => ServerStatus::Failed(e.clone()),
                ServerState::NotSpawned => ServerStatus::Starting,
            }
        }
    }
}

/// Kill the global STT server.  Call only on app exit.
pub fn kill_stt_server() {
    if let Some(cell) = STT_SERVER.get() {
        if let Ok(mut guard) = cell.lock() {
            if let ServerState::Running(mut child) =
                std::mem::replace(&mut *guard, ServerState::NotSpawned)
            {
                eprintln!("[STT] killing server on app exit");
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

// ── SttEngine ───────────────────────────────────────────────────────────

pub struct SttEngine {
    pub phase: SttPhase,
    pub state: Arc<Mutex<StreamState>>,
    stop_flag: Arc<std::sync::atomic::AtomicBool>,
    sender_thread: Option<thread::JoinHandle<()>>,
    recv_thread: Option<thread::JoinHandle<()>>,
    arecord_child: Option<Child>,
    recv_sock: Option<TcpStream>,
}

impl SttEngine {
    pub fn new() -> Self {
        let mut engine = Self {
            phase: SttPhase::Loading,
            state: Arc::new(Mutex::new(StreamState::new())),
            stop_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            sender_thread: None,
            recv_thread: None,
            arecord_child: None,
            recv_sock: None,
        };
        // Ensure the server process is spawned (non-blocking).
        // poll_readiness() will check each frame until the model is loaded.
        match ensure_server() {
            ServerStatus::Ready => engine.phase = SttPhase::Ready,
            ServerStatus::Failed(e) => engine.phase = SttPhase::Failed(e),
            ServerStatus::Starting => {} // stay Loading, poll_readiness will keep checking
        }
        engine
    }

    pub fn poll_readiness(&mut self) {
        if self.phase == SttPhase::Loading {
            match ensure_server() {
                ServerStatus::Ready => self.phase = SttPhase::Ready,
                ServerStatus::Failed(e) => self.phase = SttPhase::Failed(e),
                ServerStatus::Starting => {} // still loading, stay in Loading
            }
        }
    }

    pub fn start_listening(&mut self) {
        if self.phase != SttPhase::Ready && self.phase != SttPhase::Done {
            return;
        }
        {
            let mut s = self.state.lock().unwrap();
            // Preserve final_segments — new text is appended.
            s.partial.clear();
            s.last_segment = -1;
            s.error = None;
            s.samples_sent = 0;
            s.started_at = Some(Instant::now());
            s.finished_at = None;
        }
        self.stop_flag
            .store(false, std::sync::atomic::Ordering::SeqCst);

        let state = self.state.clone();
        let stop_flag = self.stop_flag.clone();

        let sock = match TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", SERVER_PORT).parse().unwrap(),
            Duration::from_secs(3),
        ) {
            Ok(s) => s,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.error = Some(format!("connect: {e}"));
                self.phase = SttPhase::Failed(format!("connect: {e}"));
                return;
            }
        };
        sock.set_nodelay(true).ok();

        let mut sock_clone = match sock.try_clone() {
            Ok(s) => s,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.error = Some(format!("clone: {e}"));
                self.phase = SttPhase::Failed(format!("clone: {e}"));
                return;
            }
        };

        if let Err(e) = ws_handshake(&mut sock_clone) {
            let mut s = state.lock().unwrap();
            s.error = Some(format!("hs: {e}"));
            self.phase = SttPhase::Failed(format!("hs: {e}"));
            return;
        }
        if let Err(e) = ws_send_text(&mut sock_clone, r#"{"sample_rate":16000}"#) {
            let mut s = state.lock().unwrap();
            s.error = Some(format!("init: {e}"));
            self.phase = SttPhase::Failed(format!("init: {e}"));
            return;
        }

        let mut arecord = match Command::new("arecord")
            .args([
                "-D",
                ARECORD_DEV,
                "-r",
                "16000",
                "-f",
                "S16_LE",
                "-c",
                "1",
                "-t",
                "raw",
                "-q",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.error = Some(format!("arecord: {e}"));
                self.phase = SttPhase::Failed(format!("arecord: {e}"));
                return;
            }
        };
        let stdout = arecord.stdout.take().unwrap();
        self.arecord_child = Some(arecord);

        let sock_send = match sock_clone.try_clone() {
            Ok(s) => s,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.error = Some(format!("cs: {e}"));
                self.phase = SttPhase::Failed(format!("cs: {e}"));
                return;
            }
        };
        let recv_shutdown = match sock_clone.try_clone() {
            Ok(s) => s,
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.error = Some(format!("cs2: {e}"));
                self.phase = SttPhase::Failed(format!("cs2: {e}"));
                return;
            }
        };

        let stop_flag_send = stop_flag.clone();
        let state_send = state.clone();
        let sender = thread::spawn(move || {
            let mut stdout = stdout;
            let mut sock = sock_send;
            let mut buf = vec![0u8; CHUNK_SAMPLES * 2];
            loop {
                if stop_flag_send.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let mut filled = 0;
                while filled < buf.len() {
                    match stdout.read(&mut buf[filled..]) {
                        Ok(0) => break,
                        Ok(n) => filled += n,
                        Err(_) => break,
                    }
                }
                if filled == 0 {
                    break;
                }
                let nsamp = filled / 2;
                let mut f32b: Vec<u8> = Vec::with_capacity(nsamp * 4);
                for i in (0..filled).step_by(2) {
                    let v = i16::from_le_bytes([buf[i], buf[i + 1]]);
                    f32b.extend_from_slice(&((v as f32) / 32768.0).to_le_bytes());
                }
                if ws_send_binary(&mut sock, &f32b).is_err() {
                    break;
                }
                {
                    let mut s = state_send.lock().unwrap();
                    s.samples_sent += nsamp as u64;
                }
            }
            let _ = sock;
        });

        let recv = {
            let state = state.clone();
            let stop_flag = stop_flag.clone();
            thread::spawn(move || {
                let mut sock = sock_clone;
                while !stop_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    match ws_recv_text(&mut sock) {
                        Ok(text) => {
                            if text == "Done!" || text.is_empty() {
                                break;
                            }
                            let parsed = parse_partial(&text);
                            let mut s = state.lock().unwrap();
                            if let Some(seg) = parsed.segment {
                                if seg != s.last_segment {
                                    if !s.partial.is_empty() {
                                        let partial = std::mem::take(&mut s.partial);
                                        if !s.final_segments.is_empty()
                                            && !s.final_segments.ends_with(' ')
                                        {
                                            s.final_segments.push(' ');
                                        }
                                        s.final_segments.push_str(&partial);
                                    }
                                    s.last_segment = seg;
                                }
                            }
                            if let Some(t) = parsed.text {
                                if parsed.is_final {
                                    if !t.is_empty() {
                                        if !s.final_segments.is_empty()
                                            && !s.final_segments.ends_with(' ')
                                        {
                                            s.final_segments.push(' ');
                                        }
                                        s.final_segments.push_str(&t);
                                        s.partial.clear();
                                    }
                                } else {
                                    s.partial = t;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            })
        };

        self.sender_thread = Some(sender);
        self.recv_thread = Some(recv);
        self.recv_sock = Some(recv_shutdown);
        self.phase = SttPhase::Listening;
    }

    pub fn stop_listening(&mut self) {
        if self.phase != SttPhase::Listening {
            return;
        }
        self.stop_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // Shutdown recv socket so the blocking read returns immediately.
        if let Some(s) = self.recv_sock.take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        if let Some(mut c) = self.arecord_child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(t) = self.sender_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.recv_thread.take() {
            let _ = t.join();
        }
        {
            let mut s = self.state.lock().unwrap();
            if !s.partial.is_empty() {
                let partial = std::mem::take(&mut s.partial);
                if !s.final_segments.is_empty() && !s.final_segments.ends_with(' ') {
                    s.final_segments.push(' ');
                }
                s.final_segments.push_str(&partial);
            }
            s.finished_at = Some(Instant::now());
            if let Some(e) = s.error.clone() {
                self.phase = SttPhase::Failed(e);
            } else {
                self.phase = SttPhase::Done;
            }
        }
    }

    pub fn clear_text(&mut self) {
        {
            let mut s = self.state.lock().unwrap();
            s.clear();
        }
        if matches!(
            self.phase,
            SttPhase::Done | SttPhase::Failed(_) | SttPhase::Ready
        ) {
            self.phase = SttPhase::Ready;
        }
    }

    /// Return full accumulated text and reset the engine for next recording.
    /// Phase stays as Done/Failed (caller decides).
    pub fn flush_text(&mut self) -> String {
        let mut s = self.state.lock().unwrap();
        let text = s.full_text();
        s.clear();
        text
    }

    pub fn poll_session(&mut self) {
        if self.phase == SttPhase::Listening {
            let err = self.state.lock().unwrap().error.clone();
            if let Some(e) = err {
                self.stop_flag
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                if let Some(mut c) = self.arecord_child.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                if let Some(t) = self.sender_thread.take() {
                    let _ = t.join();
                }
                if let Some(t) = self.recv_thread.take() {
                    let _ = t.join();
                }
                self.phase = SttPhase::Failed(e);
            }
        }
    }

    pub fn kill_server(&mut self) {
        // Stop listening if active — but the global server process stays alive.
        if self.phase == SttPhase::Listening {
            self.stop_listening();
        }
    }

    pub fn metrics_text(&self) -> String {
        let st = self.state.lock().unwrap();
        match &self.phase {
            SttPhase::Loading => "loading model… (~40 s)".to_string(),
            SttPhase::Ready => "ready · press A".to_string(),
            SttPhase::Listening => format!("listening · {:.1}s", st.elapsed_secs()),
            SttPhase::Done => {
                if let (Some(t0), Some(t1)) = (st.started_at, st.finished_at) {
                    let el = t1.duration_since(t0).as_secs_f32();
                    let asy = st.elapsed_secs();
                    let rtf = if asy > 0.0 { el / asy } else { 0.0 };
                    format!("{:.2}s · RTF {:.2}", el, rtf)
                } else {
                    "done".into()
                }
            }
            SttPhase::Failed(_) => "error".into(),
        }
    }
}

impl Drop for SttEngine {
    fn drop(&mut self) {
        self.kill_server();
    }
}

// ── websocket helpers ───────────────────────────────────────────────────

fn ws_handshake(sock: &mut TcpStream) -> Result<(), String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nonce: u128 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key_b64 = base64_encode(&nonce.to_le_bytes());
    let req = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: {}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n",
        key_b64
    );
    sock.write_all(req.as_bytes())
        .map_err(|e| format!("write: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut buf = [0u8; 1024];
    let n = sock.read(&mut buf).map_err(|e| format!("read: {e}"))?;
    if !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
        return Err("bad handshake".into());
    }
    sock.set_read_timeout(None).ok();
    Ok(())
}

fn ws_send_frame(sock: &mut TcpStream, opcode: u8, payload: &[u8]) -> Result<(), String> {
    let mut h: Vec<u8> = Vec::new();
    h.push(0x80 | opcode);
    let len = payload.len();
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    if len < 126 {
        h.push(0x80 | len as u8);
    } else if len < 65536 {
        h.push(0x80 | 126);
        h.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        h.push(0x80 | 127);
        h.extend_from_slice(&(len as u64).to_be_bytes());
    }
    h.extend_from_slice(&mask);
    let masked: Vec<u8> = payload
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ mask[i % 4])
        .collect();
    sock.write_all(&h).map_err(|e| format!("wf: {e}"))?;
    sock.write_all(&masked).map_err(|e| format!("wp: {e}"))?;
    Ok(())
}

fn ws_send_text(s: &mut TcpStream, t: &str) -> Result<(), String> {
    ws_send_frame(s, 0x01, t.as_bytes())
}

fn ws_send_binary(s: &mut TcpStream, b: &[u8]) -> Result<(), String> {
    ws_send_frame(s, 0x02, b)
}

fn ws_recv_text(sock: &mut TcpStream) -> Result<String, String> {
    let mut hdr = [0u8; 2];
    sock.read_exact(&mut hdr).map_err(|e| format!("rh: {e}"))?;
    let opcode = hdr[0] & 0x0f;
    let masked = hdr[1] & 0x80 != 0;
    let mut len = (hdr[1] & 0x7f) as usize;
    if len == 126 {
        let mut e = [0u8; 2];
        sock.read_exact(&mut e).map_err(|e| format!("l: {e}"))?;
        len = u16::from_be_bytes(e) as usize;
    } else if len == 127 {
        let mut e = [0u8; 8];
        sock.read_exact(&mut e).map_err(|e| format!("l: {e}"))?;
        len = u64::from_be_bytes(e) as usize;
    }
    let mut mask = [0u8; 4];
    if masked {
        sock.read_exact(&mut mask).map_err(|e| format!("m: {e}"))?;
    }
    let mut payload = vec![0u8; len];
    sock.read_exact(&mut payload)
        .map_err(|e| format!("p: {e}"))?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    if opcode == 0x01 || opcode == 0x00 {
        Ok(String::from_utf8_lossy(&payload).to_string())
    } else if opcode == 0x08 {
        Err("close".into())
    } else {
        Err(format!("op={:#x}", opcode))
    }
}

fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() {
            input[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < input.len() {
            input[i + 2] as u32
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if i + 1 < input.len() {
            out.push(T[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(T[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

struct ParsedPartial {
    text: Option<String>,
    segment: Option<i64>,
    is_final: bool,
}

fn parse_partial(json: &str) -> ParsedPartial {
    ParsedPartial {
        text: json_field_string(json, "text"),
        segment: json_field_int(json, "segment"),
        is_final: json_field_bool(json, "is_final"),
    }
}

fn json_field_string(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let i = s.find(&pat)?;
    let rest = &s[i + pat.len()..];
    let colon = rest.find(':')?;
    let after = &rest[colon + 1..];
    let q = after.find('"')?;
    let a2 = &after[q + 1..];
    let end = a2.find('"')?;
    Some(a2[..end].to_string())
}

fn json_field_int(s: &str, key: &str) -> Option<i64> {
    let pat = format!("\"{}\"", key);
    let i = s.find(&pat)?;
    let rest = &s[i + pat.len()..];
    let colon = rest.find(':')?;
    let after = &rest[colon + 1..];
    let tok: String = after
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    tok.parse().ok()
}

fn json_field_bool(s: &str, key: &str) -> bool {
    let pat = format!("\"{}\"", key);
    if let Some(i) = s.find(&pat) {
        let rest = &s[i + pat.len()..];
        if let Some(c) = rest.find(':') {
            return rest[c + 1..].trim_start().starts_with("true");
        }
    }
    false
}
