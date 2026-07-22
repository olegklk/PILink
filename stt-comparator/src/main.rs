// STT Single (streaming) — PortMaster app for Anbernic RG35XX Pro.
//
// One app = one model. The model is selected by a CLI argument ("int8" or "full")
// and is loaded at startup (the sherpa-onnx-online-websocket-server is spawned in
// App::new). The whole screen is one text field.
//
// Controls:
//   A / Enter / Space = start/stop streaming
//   D-Pad Up/Down = scroll text field (also L2/R2)
//   Y / Backspace = clear text
//   X = clear text (alias)
//   B / Esc / Start = exit
//
// The previous recognized text is NOT erased when starting a new recording —
// new text is appended. Clear explicitly with Y / Backspace.

use eframe::egui;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SCREEN_W: f32 = 640.0;
const SCREEN_H: f32 = 480.0;
const SHERPA_ROOT: &str = "/storage/sherpa-onnx";
const BIN_WS: &str =
    "/storage/sherpa-onnx/sherpa-onnx-v1.10.45-linux-aarch64-static/bin/sherpa-onnx-online-websocket-server";
const ARECORD_DEV: &str = "plughw:1,0";
const CHUNK_SAMPLES: usize = 8000;
const SERVER_PORT: u16 = 6001;
const TEXT_FONT: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ModelKind { Int8, Full }

impl ModelKind {
    fn from_arg(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "full" | "fp32" => Self::Full,
            _ => Self::Int8,
        }
    }
    fn dir(self) -> &'static str {
        match self {
            Self::Int8 => "sherpa-onnx-streaming-zipformer-small-ru-vosk-int8-2025-08-16",
            Self::Full => "sherpa-onnx-streaming-zipformer-small-ru-vosk-2025-08-16",
        }
    }
    fn label(self) -> &'static str { match self { Self::Int8 => "INT8", Self::Full => "FULL" } }
    fn subtitle(self) -> &'static str { match self { Self::Int8 => "25 MB · quantized", Self::Full => "87 MB · fp32" } }
    fn title(self) -> &'static str { match self { Self::Int8 => "STT INT8", Self::Full => "STT FULL" } }
    fn encoder(self) -> String {
        match self {
            Self::Int8 => format!("{}/{}/encoder.int8.onnx", SHERPA_ROOT, self.dir()),
            Self::Full => format!("{}/{}/encoder.onnx", SHERPA_ROOT, self.dir()),
        }
    }
    fn decoder(self) -> String { format!("{}/{}/decoder.onnx", SHERPA_ROOT, self.dir()) }
    fn joiner(self) -> String {
        match self {
            Self::Int8 => format!("{}/{}/joiner.int8.onnx", SHERPA_ROOT, self.dir()),
            Self::Full => format!("{}/{}/joiner.onnx", SHERPA_ROOT, self.dir()),
        }
    }
    fn tokens(self) -> String { format!("{}/{}/tokens.txt", SHERPA_ROOT, self.dir()) }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Phase {
    Loading,
    Ready,
    Listening,
    Done,
    Failed(String),
}

struct StreamState {
    partial: String,
    final_segments: String,
    last_segment: i64,
    error: Option<String>,
    samples_sent: u64,
    started_at: Option<Instant>,
    finished_at: Option<Instant>,
}
impl StreamState {
    fn new() -> Self {
        Self { partial: String::new(), final_segments: String::new(), last_segment: -1,
            error: None, samples_sent: 0, started_at: None, finished_at: None }
    }
}

struct App {
    model: ModelKind,
    phase: Phase,
    state: Arc<Mutex<StreamState>>,
    stop_flag: Arc<std::sync::atomic::AtomicBool>,
    sender_thread: Option<thread::JoinHandle<()>>,
    recv_thread: Option<thread::JoinHandle<()>>,
    arecord_child: Option<Child>,
    server: Option<Child>,
    recv_sock: Option<TcpStream>,
    scroll: f32,
    max_scroll: f32,
    user_scrolled: bool,
}

impl App {
    fn new(model: ModelKind) -> Self {
        let mut s = Self {
            model, phase: Phase::Loading,
            state: Arc::new(Mutex::new(StreamState::new())),
            stop_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            sender_thread: None, recv_thread: None, arecord_child: None, server: None,
            recv_sock: None,
            scroll: 0.0, max_scroll: 0.0, user_scrolled: false,
        };
        s.spawn_server();
        s
    }

    fn spawn_server(&mut self) {
        let model = self.model;
        let log_path = "/tmp/stt_ws_server.log";
        let child = Command::new(BIN_WS)
            .args([
                format!("--port={}", SERVER_PORT),
                "--num-work-threads=2".into(),
                format!("--tokens={}", model.tokens()),
                format!("--encoder={}", model.encoder()),
                format!("--decoder={}", model.decoder()),
                format!("--joiner={}", model.joiner()),
                "--max-batch-size=2".into(),
                "--loop-interval-ms=10".into(),
                format!("--log-file={}", log_path),
            ])
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        self.server = child;
    }

    fn poll_readiness(&mut self) {
        if self.phase == Phase::Loading {
            if TcpStream::connect_timeout(
                &format!("127.0.0.1:{}", SERVER_PORT).parse().unwrap(),
                Duration::from_millis(100),
            ).is_ok() {
                self.phase = Phase::Ready;
            }
        }
    }

    fn start_listening(&mut self) {
        if self.phase != Phase::Ready && self.phase != Phase::Done { return; }
        {
            let mut s = self.state.lock().unwrap();
            // NOTE: final_segments is intentionally preserved so previous text
            // is not erased on a new recording. Clear it only via Y/Backspace.
            s.partial.clear(); s.last_segment = -1;
            s.error = None; s.samples_sent = 0;
            s.started_at = Some(Instant::now()); s.finished_at = None;
        }
        self.stop_flag.store(false, std::sync::atomic::Ordering::SeqCst);
        self.scroll = 0.0; self.user_scrolled = false;

        let state = self.state.clone();
        let stop_flag = self.stop_flag.clone();
        let sock = match TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", SERVER_PORT).parse().unwrap(), Duration::from_secs(3),
        ) { Ok(s) => s, Err(e) => { let mut s = state.lock().unwrap(); s.error = Some(format!("connect: {e}")); self.phase = Phase::Failed(format!("connect: {e}")); return; } };
        sock.set_nodelay(true).ok();
        let mut sock_clone = match sock.try_clone() { Ok(s) => s, Err(e) => { let mut s = state.lock().unwrap(); s.error = Some(format!("clone: {e}")); self.phase = Phase::Failed(format!("clone: {e}")); return; } };
        if let Err(e) = ws_handshake(&mut sock_clone) { let mut s = state.lock().unwrap(); s.error = Some(format!("hs: {e}")); self.phase = Phase::Failed(format!("hs: {e}")); return; }
        if let Err(e) = ws_send_text(&mut sock_clone, r#"{"sample_rate":16000}"#) { let mut s = state.lock().unwrap(); s.error = Some(format!("init: {e}")); self.phase = Phase::Failed(format!("init: {e}")); return; }

        let mut arecord = match Command::new("arecord")
            .args(["-D", ARECORD_DEV, "-r", "16000", "-f", "S16_LE", "-c", "1", "-t", "raw", "-q"])
            .stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        { Ok(c) => c, Err(e) => { let mut s = state.lock().unwrap(); s.error = Some(format!("arecord: {e}")); self.phase = Phase::Failed(format!("arecord: {e}")); return; } };
        let stdout = arecord.stdout.take().unwrap();
        self.arecord_child = Some(arecord);

        let sock_send = match sock_clone.try_clone() { Ok(s) => s, Err(e) => { let mut s = state.lock().unwrap(); s.error = Some(format!("cs: {e}")); self.phase = Phase::Failed(format!("cs: {e}")); return; } };
        let recv_shutdown = match sock_clone.try_clone() { Ok(s) => s, Err(e) => { let mut s = state.lock().unwrap(); s.error = Some(format!("cs2: {e}")); self.phase = Phase::Failed(format!("cs2: {e}")); return; } };
        let stop_flag_send = stop_flag.clone();
        let state_send = state.clone();
        let sender = {
            let mut stdout = stdout;
            thread::spawn(move || {
                let mut sock = sock_send;
                let mut buf = vec![0u8; CHUNK_SAMPLES * 2];
                loop {
                    if stop_flag_send.load(std::sync::atomic::Ordering::SeqCst) { break; }
                    let mut filled = 0;
                    while filled < buf.len() {
                        match stdout.read(&mut buf[filled..]) {
                            Ok(0) => break, Ok(n) => filled += n, Err(_) => break,
                        }
                    }
                    if filled == 0 { break; }
                    let nsamp = filled / 2;
                    let mut f32b: Vec<u8> = Vec::with_capacity(nsamp * 4);
                    for i in (0..filled).step_by(2) {
                        let v = i16::from_le_bytes([buf[i], buf[i + 1]]);
                        f32b.extend_from_slice(&((v as f32) / 32768.0).to_le_bytes());
                    }
                    if ws_send_binary(&mut sock, &f32b).is_err() { break; }
                    { let mut s = state_send.lock().unwrap(); s.samples_sent += nsamp as u64; }
                }
                let _ = sock;
            })
        };
        let recv = {
            let state = state.clone();
            let stop_flag = stop_flag.clone();
            thread::spawn(move || {
                let mut sock = sock_clone;
                while !stop_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    match ws_recv_text(&mut sock) {
                        Ok(text) => {
                            if text == "Done!" || text.is_empty() { break; }
                            let parsed = parse_partial(&text);
                            let mut s = state.lock().unwrap();
                            if let Some(seg) = parsed.segment {
                                if seg != s.last_segment {
                                    if !s.partial.is_empty() {
                                        let partial = std::mem::take(&mut s.partial);
                                        if !s.final_segments.is_empty() && !s.final_segments.ends_with(' ') { s.final_segments.push(' '); }
                                        s.final_segments.push_str(&partial);
                                    }
                                    s.last_segment = seg;
                                }
                            }
                            if let Some(t) = parsed.text {
                                if parsed.is_final {
                                    if !t.is_empty() {
                                        if !s.final_segments.is_empty() && !s.final_segments.ends_with(' ') { s.final_segments.push(' '); }
                                        s.final_segments.push_str(&t);
                                        s.partial.clear();
                                    }
                                } else { s.partial = t; }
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
        self.phase = Phase::Listening;
    }

    fn stop_listening(&mut self) {
        if self.phase != Phase::Listening { return; }
        self.stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        // Shutdown the recv socket's read side so ws_recv_text's blocking
        // read_exact returns immediately instead of hanging join() when the
        // server has nothing more to send.
        if let Some(s) = self.recv_sock.take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        if let Some(mut c) = self.arecord_child.take() { let _ = c.kill(); let _ = c.wait(); }
        if let Some(t) = self.sender_thread.take() { let _ = t.join(); }
        if let Some(t) = self.recv_thread.take() { let _ = t.join(); }
        {
            let mut s = self.state.lock().unwrap();
            if !s.partial.is_empty() {
                let partial = std::mem::take(&mut s.partial);
                if !s.final_segments.is_empty() && !s.final_segments.ends_with(' ') { s.final_segments.push(' '); }
                s.final_segments.push_str(&partial);
            }
            s.finished_at = Some(Instant::now());
            if let Some(e) = s.error.clone() { self.phase = Phase::Failed(e); }
            else { self.phase = Phase::Done; }
        }
    }

    fn clear_text(&mut self) {
        {
            let mut s = self.state.lock().unwrap();
            s.partial.clear(); s.final_segments.clear(); s.last_segment = -1;
            s.error = None; s.samples_sent = 0; s.started_at = None; s.finished_at = None;
        }
        self.scroll = 0.0; self.max_scroll = 0.0; self.user_scrolled = false;
        if matches!(self.phase, Phase::Done | Phase::Failed(_) | Phase::Ready) { self.phase = Phase::Ready; }
    }

    fn poll_session(&mut self) {
        if self.phase == Phase::Listening {
            let err = self.state.lock().unwrap().error.clone();
            if let Some(e) = err {
                self.stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                if let Some(mut c) = self.arecord_child.take() { let _ = c.kill(); let _ = c.wait(); }
                if let Some(t) = self.sender_thread.take() { let _ = t.join(); }
                if let Some(t) = self.recv_thread.take() { let _ = t.join(); }
                self.phase = Phase::Failed(e);
            }
        }
    }

    fn scroll(&mut self, delta: f32) {
        // Clamp to [0, max_scroll]; if content fits (max_scroll==0) do nothing.
        if self.max_scroll <= 0.0 { return; }
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll);
        // "user_scrolled" means the user moved away from the bottom. When they
        // scroll back down to the bottom, resume auto-follow (stick_to_bottom).
        self.user_scrolled = self.scroll < self.max_scroll - 0.5;
    }

    fn kill_server(&mut self) {
        if let Some(mut c) = self.server.take() { let _ = c.kill(); let _ = c.wait(); }
    }
}

// ---- websocket ----
fn ws_handshake(sock: &mut TcpStream) -> Result<(), String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nonce: u128 = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let key_b64 = base64_encode(&nonce.to_le_bytes());
    let req = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n", key_b64);
    sock.write_all(req.as_bytes()).map_err(|e| format!("write: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut buf = [0u8; 1024];
    let n = sock.read(&mut buf).map_err(|e| format!("read: {e}"))?;
    if !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") { return Err("bad handshake".into()); }
    sock.set_read_timeout(None).ok();
    Ok(())
}
fn ws_send_frame(sock: &mut TcpStream, opcode: u8, payload: &[u8]) -> Result<(), String> {
    let mut h: Vec<u8> = Vec::new(); h.push(0x80 | opcode);
    let len = payload.len(); let mask = [0x12u8, 0x34, 0x56, 0x78];
    if len < 126 { h.push(0x80 | len as u8); }
    else if len < 65536 { h.push(0x80 | 126); h.extend_from_slice(&(len as u16).to_be_bytes()); }
    else { h.push(0x80 | 127); h.extend_from_slice(&(len as u64).to_be_bytes()); }
    h.extend_from_slice(&mask);
    let masked: Vec<u8> = payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]).collect();
    sock.write_all(&h).map_err(|e| format!("wf: {e}"))?;
    sock.write_all(&masked).map_err(|e| format!("wp: {e}"))?;
    Ok(())
}
fn ws_send_text(s: &mut TcpStream, t: &str) -> Result<(), String> { ws_send_frame(s, 0x01, t.as_bytes()) }
fn ws_send_binary(s: &mut TcpStream, b: &[u8]) -> Result<(), String> { ws_send_frame(s, 0x02, b) }
fn ws_recv_text(sock: &mut TcpStream) -> Result<String, String> {
    let mut hdr = [0u8; 2];
    sock.read_exact(&mut hdr).map_err(|e| format!("rh: {e}"))?;
    let opcode = hdr[0] & 0x0f; let masked = hdr[1] & 0x80 != 0;
    let mut len = (hdr[1] & 0x7f) as usize;
    if len == 126 { let mut e = [0u8; 2]; sock.read_exact(&mut e).map_err(|e| format!("l: {e}"))?; len = u16::from_be_bytes(e) as usize; }
    else if len == 127 { let mut e = [0u8; 8]; sock.read_exact(&mut e).map_err(|e| format!("l: {e}"))?; len = u64::from_be_bytes(e) as usize; }
    let mut mask = [0u8; 4]; if masked { sock.read_exact(&mut mask).map_err(|e| format!("m: {e}"))?; }
    let mut payload = vec![0u8; len]; sock.read_exact(&mut payload).map_err(|e| format!("p: {e}"))?;
    if masked { for (i, b) in payload.iter_mut().enumerate() { *b ^= mask[i % 4]; } }
    if opcode == 0x01 || opcode == 0x00 { Ok(String::from_utf8_lossy(&payload).to_string()) }
    else if opcode == 0x08 { Err("close".into()) } else { Err(format!("op={:#x}", opcode)) }
}
fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new(); let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32; let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 }; let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char); out.push(T[((n >> 12) & 63) as usize] as char);
        if i + 1 < input.len() { out.push(T[((n >> 6) & 63) as usize] as char); } else { out.push('='); }
        if i + 2 < input.len() { out.push(T[(n & 63) as usize] as char); } else { out.push('='); }
        i += 3;
    }
    out
}
struct ParsedPartial { text: Option<String>, segment: Option<i64>, is_final: bool }
fn parse_partial(json: &str) -> ParsedPartial {
    ParsedPartial { text: json_field_string(json, "text"), segment: json_field_int(json, "segment"), is_final: json_field_bool(json, "is_final") }
}
fn json_field_string(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key); let i = s.find(&pat)?; let rest = &s[i + pat.len()..]; let colon = rest.find(':')?; let after = &rest[colon + 1..]; let q = after.find('"')?; let a2 = &after[q + 1..]; let end = a2.find('"')?; Some(a2[..end].to_string())
}
fn json_field_int(s: &str, key: &str) -> Option<i64> {
    let pat = format!("\"{}\"", key); let i = s.find(&pat)?; let rest = &s[i + pat.len()..]; let colon = rest.find(':')?; let after = &rest[colon + 1..]; let tok: String = after.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect(); tok.parse().ok()
}
fn json_field_bool(s: &str, key: &str) -> bool {
    let pat = format!("\"{}\"", key); if let Some(i) = s.find(&pat) { let rest = &s[i + pat.len()..]; if let Some(c) = rest.find(':') { return rest[c + 1..].trim_start().starts_with("true"); } } false
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_readiness();
        self.poll_session();
        ctx.request_repaint_after(Duration::from_millis(100));

        ctx.input(|i| {
            let mut do_toggle = false;
            let mut do_clear = false;
            let mut quit = false;
            let mut scroll_delta = 0.0f32;
            for ev in i.events.iter() {
                if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                    match key {
                        egui::Key::Enter | egui::Key::Space => do_toggle = true,
                        egui::Key::Backspace | egui::Key::X => do_clear = true,
                        egui::Key::Escape | egui::Key::Q => quit = true,
                        egui::Key::ArrowUp => scroll_delta -= 140.0,
                        egui::Key::ArrowDown => scroll_delta += 140.0,
                        egui::Key::PageUp => scroll_delta -= 140.0,
                        egui::Key::PageDown => scroll_delta += 140.0,
                        _ => {}
                    }
                }
            }
            if scroll_delta != 0.0 { self.scroll(scroll_delta); }
            if do_toggle {
                if self.phase == Phase::Listening { self.stop_listening(); } else { self.start_listening(); }
            }
            if do_clear { self.clear_text(); }
            if quit {
                eprintln!("[STT] quit requested (Esc/Q pressed)");
                if self.phase == Phase::Listening { self.stop_listening(); }
                self.kill_server();
                std::process::exit(0);
            }
        });

        let bg = egui::Color32::from_rgb(18, 20, 28);
        let panel_bg = egui::Color32::from_rgb(28, 32, 44);
        let accent = egui::Color32::from_rgb(96, 165, 250);
        let accent_rec = egui::Color32::from_rgb(239, 68, 68);
        let accent_done = egui::Color32::from_rgb(34, 197, 94);
        let accent_load = egui::Color32::from_rgb(251, 191, 36);
        let accent_yellow = egui::Color32::from_rgb(250, 204, 21);
        let muted = egui::Color32::from_rgb(148, 163, 184);
        ctx.set_visuals(egui::Visuals::dark());

        let model = self.model;
        let phase = self.phase.clone();
        let st = self.state.lock().unwrap();
        let final_text = st.final_segments.clone();
        let partial_text = st.partial.clone();
        let samples = st.samples_sent;
        let started = st.started_at; let finished = st.finished_at;
        drop(st);
        let err_text = if let Phase::Failed(e) = &self.phase { Some(e.clone()) } else { None };
        let metrics = match &phase {
            Phase::Loading => "loading model… (~40 s)".to_string(),
            Phase::Ready => "ready · press A".to_string(),
            Phase::Listening => format!("listening · {:.1}s", samples as f32 / 16000.0),
            Phase::Done => {
                if let (Some(t0), Some(t1)) = (started, finished) {
                    let el = t1.duration_since(t0).as_secs_f32();
                    let asy = samples as f32 / 16000.0;
                    let rtf = if asy > 0.0 { el / asy } else { 0.0 };
                    format!("{:.2}s · RTF {:.2}", el, rtf)
                } else { "done".into() }
            }
            Phase::Failed(_) => "error".into(),
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(bg).inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 8.0, bottom: 18.0 }))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);

                // Header row: title + subtitle on the left, big status pill on the right.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(egui::RichText::new(model.label()).color(egui::Color32::WHITE).size(22.0).strong());
                    ui.label(egui::RichText::new(model.subtitle()).color(muted).size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (pill_text, pill_col) = match &phase {
                            Phase::Loading => ("LOADING…", accent_load),
                            Phase::Ready => ("READY", accent_done),
                            Phase::Listening => ("● LISTENING", accent_rec),
                            Phase::Done => ("DONE", accent_done),
                            Phase::Failed(_) => ("ERROR", accent_rec),
                        };
                        egui::Frame::group(ui.style())
                            .fill(pill_col.linear_multiply(0.20)).stroke(egui::Stroke::new(1.5, pill_col)).rounding(8.0)
                            .inner_margin(egui::Margin::symmetric(16.0, 6.0))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(pill_text).color(pill_col).size(16.0).strong());
                            });
                    });
                });

                ui.add_space(4.0);

                // Full-screen text field — takes all remaining space minus the metrics row.
                let metrics_h = 40.0;
                let avail = ui.available_size();
                let text_h = (avail.y - metrics_h - 4.0).max(120.0);
                egui::Frame::group(ui.style())
                    .fill(panel_bg).stroke(egui::Stroke::new(2.0, accent)).rounding(10.0)
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_height(text_h);
                        ui.set_max_height(text_h);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let listening = phase == Phase::Listening;
                            // Auto-follow while listening unless the user scrolled up to read.
                            // We deterministically force scroll = max_scroll (bottom) every frame
                            // when following, rather than relying on egui's stick_to_bottom.
                            if listening && !self.user_scrolled && self.max_scroll > 0.0 {
                                self.scroll = self.max_scroll;
                            }
                            let sa = egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .scroll_offset(egui::vec2(0.0, self.scroll));
                            let out = sa.show(ui, |ui| {
                                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                    if let Some(e) = &err_text {
                                        ui.label(egui::RichText::new(e).color(accent_rec).size(16.0));
                                    } else if final_text.is_empty() && partial_text.is_empty() {
                                        let hint = match phase {
                                            Phase::Loading => "Loading model… (~40 s)",
                                            Phase::Listening => "Listening… speak now",
                                            Phase::Done => "Press A to record again",
                                            _ => "Press A to start",
                                        };
                                        ui.label(egui::RichText::new(hint).color(muted).size(18.0));
                                    } else {
                                        // Render final (white) + partial (yellow while listening)
                                        // as ONE flowing paragraph via LayoutJob, so the partial
                                        // appears inline at the end of the final text on the same
                                        // line and wraps naturally — not on a separate line.
                                        let mut job = egui::text::LayoutJob::default();
                                        job.wrap = egui::text::TextWrapping::wrap_at_width(ui.available_width().max(1.0));
                                        let font = egui::FontId::proportional(TEXT_FONT);
                                        if !final_text.is_empty() {
                                            job.append(&final_text, 0.0, egui::TextFormat {
                                                font_id: font.clone(),
                                                color: egui::Color32::WHITE,
                                                ..Default::default()
                                            });
                                        }
                                        if !partial_text.is_empty() {
                                            let pcol = if listening { accent_yellow } else { egui::Color32::WHITE };
                                            job.append(&partial_text, 0.0, egui::TextFormat {
                                                font_id: font.clone(),
                                                color: pcol,
                                                ..Default::default()
                                            });
                                        }
                                        ui.label(job);
                                    }
                                });
                            });
                            // Compute how far content can scroll (content_height - viewport_height).
                            // When content fits the viewport, max_scroll == 0 → no scrolling.
                            let vp_h = out.inner_rect.height();
                            let content_h = out.content_size.y;
                            self.max_scroll = (content_h - vp_h).max(0.0);
                            if self.scroll > self.max_scroll { self.scroll = self.max_scroll; }
                            // If the user is at the bottom, clear user_scrolled so auto-follow resumes.
                            if self.scroll >= self.max_scroll - 0.5 { self.user_scrolled = false; }
                        });
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.set_min_height(22.0);
                    let mcol = match &phase { Phase::Listening => accent_yellow, Phase::Done => accent_done, Phase::Failed(_) => accent_rec, Phase::Loading => accent_load, _ => muted };
                    ui.label(egui::RichText::new(&metrics).color(mcol).size(16.0).monospace().strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new("A:Start/Stop  ⇅:Scroll  Y:Clear  B:Exit").color(muted).size(11.0));
                    });
                });
            });
    }
}

fn main() -> eframe::Result {
    eprintln!("[STT] start args={:?}", std::env::args().collect::<Vec<_>>());
    let arg = std::env::args().nth(1).unwrap_or_else(|| "int8".into());
    let model = ModelKind::from_arg(&arg);
    eprintln!("[STT] model={:?} title={}", model, model.title());
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([SCREEN_W, SCREEN_H]).with_resizable(false).with_fullscreen(false),
        ..Default::default()
    };
    eframe::run_native(model.title(), opts, Box::new(move |_cc| Ok(Box::new(App::new(model)))))
}
