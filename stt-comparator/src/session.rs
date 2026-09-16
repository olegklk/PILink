// PI Link — session types and PI RPC client.
//
// Data model for sessions, messages, models, token usage.
// PiRpcClient communicates with PI daemon via `pi --mode rpc` using
// JSONL protocol over TCP (through pi_relay.py bridge on Mac side).
//
// Protocol reference: https://pi.dev/docs/latest/rpc

use std::fmt;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::status_images::DisplayState;

// ── Models ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub provider: String,
    pub model: String,
}

impl Model {
    pub fn new(provider: &str, model: &str) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
        }
    }

    pub fn display_name(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)
    }
}

// ── Thinking level ─────────────────────────────────────────────────────

/// Thinking budget level for the current model.
/// Queried via `get_state` (field `thinkingLevel`), cycled via `cycle_thinking_level`.
/// Available levels depend on the model — some only support off/low/medium/high,
/// others also expose xhigh/max. We store whatever PI returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThinkingLevel {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ThinkingLevel {
    /// Short label shown in the UI header.
    pub fn label(&self) -> &'static str {
        match self {
            ThinkingLevel::Off => "think:off",
            ThinkingLevel::Minimal => "think:min",
            ThinkingLevel::Low => "think:low",
            ThinkingLevel::Medium => "think:med",
            ThinkingLevel::High => "think:high",
            ThinkingLevel::XHigh => "think:xhi",
            ThinkingLevel::Max => "think:max",
        }
    }

    /// Parse from the RPC string (get_state `thinkingLevel` or cycle_thinking_level `level`).
    pub fn from_rpc(s: &str) -> Self {
        match s {
            "off" => ThinkingLevel::Off,
            "minimal" => ThinkingLevel::Minimal,
            "low" => ThinkingLevel::Low,
            "medium" => ThinkingLevel::Medium,
            "high" => ThinkingLevel::High,
            "xhigh" => ThinkingLevel::XHigh,
            "max" => ThinkingLevel::Max,
            _ => ThinkingLevel::Off,
        }
    }
}

impl Default for ThinkingLevel {
    fn default() -> Self {
        ThinkingLevel::Medium
    }
}

// ── Token usage ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct TokenUsage {
    pub used: u64,
    pub limit: u64,
    pub cost_usd: f64,
}

impl TokenUsage {
    /// Token part: "41k/1M (4%)" or "178k/1M (17%)"
    pub fn display_tokens(&self) -> String {
        if self.limit == 0 && self.used == 0 {
            return "\u{2014}".to_string(); // —
        }
        if self.limit > 0 && self.used > 0 {
            let pct = self.used as f64 / self.limit as f64 * 100.0;
            let used_str = if self.used >= 1_000_000 {
                format!("{:.1}M", self.used as f64 / 1_000_000.0)
            } else {
                format!("{:.0}k", self.used as f64 / 1000.0)
            };
            let limit_str = if self.limit >= 1_000_000 {
                format!("{}M", self.limit / 1_000_000)
            } else {
                format!("{:.0}k", self.limit as f64 / 1000.0)
            };
            format!("{}/{} ({:.0}%)", used_str, limit_str, pct)
        } else if self.used > 0 {
            let used_str = if self.used >= 1_000_000 {
                format!("{:.1}M", self.used as f64 / 1_000_000.0)
            } else {
                format!("{:.0}k", self.used as f64 / 1000.0)
            };
            used_str
        } else if self.limit > 0 {
            if self.limit >= 1_000_000 {
                format!("{}M", self.limit / 1_000_000)
            } else {
                format!("{:.0}k", self.limit as f64 / 1000.0)
            }
        } else {
            "\u{2014}".to_string()
        }
    }

    /// Cost part: "$0.03" or empty if no cost.
    pub fn display_cost(&self) -> String {
        if self.cost_usd > 0.0 {
            format!("${:.2}", self.cost_usd)
        } else {
            String::new()
        }
    }

    pub fn display_short(&self) -> String {
        if self.limit == 0 && self.cost_usd == 0.0 && self.used == 0 {
            return "\u{2014}".to_string(); // — (no data yet)
        }
        if self.limit > 0 && self.used > 0 {
            // Both tokens and context window known — full format: 178k/1M (17%) $3.15
            let pct = self.used as f64 / self.limit as f64 * 100.0;
            let used_str = if self.used >= 1_000_000 {
                format!("{:.1}M", self.used as f64 / 1_000_000.0)
            } else {
                format!("{:.0}k", self.used as f64 / 1000.0)
            };
            let limit_str = if self.limit >= 1_000_000 {
                format!("{}M", self.limit / 1_000_000)
            } else {
                format!("{:.0}k", self.limit as f64 / 1000.0)
            };
            if self.cost_usd > 0.0 {
                format!(
                    "{}/{} ({:.0}%) ${:.2}",
                    used_str, limit_str, pct, self.cost_usd
                )
            } else {
                format!("{}/{} ({:.0}%)", used_str, limit_str, pct)
            }
        } else if self.used > 0 && self.cost_usd > 0.0 {
            // Tokens known but no context window — show tokens + cost
            let used_str = if self.used >= 1_000_000 {
                format!("{:.1}M", self.used as f64 / 1_000_000.0)
            } else {
                format!("{:.0}k", self.used as f64 / 1000.0)
            };
            format!("{} ${:.2}", used_str, self.cost_usd)
        } else if self.cost_usd > 0.0 {
            // Only cost known (historical session with no token data)
            format!("${:.2}", self.cost_usd)
        } else if self.limit > 0 {
            // Only context window known
            if self.limit >= 1_000_000 {
                format!("{}M", self.limit / 1_000_000)
            } else {
                format!("{:.0}k", self.limit as f64 / 1000.0)
            }
        } else {
            "\u{2014}".to_string()
        }
    }
}

// ── Session ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum SessionStatus {
    Working,
    WaitingUserInput,
    Done,
}

impl SessionStatus {
    pub fn label(&self) -> &str {
        match self {
            SessionStatus::Working => "Working",
            SessionStatus::WaitingUserInput => "Waiting Input",
            SessionStatus::Done => "Done",
        }
    }
}

// ── Extension UI dialogs (PI questions) ──────────────────────────────────

/// Method of an extension UI dialog that expects an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum DialogMethod {
    /// Choose one option from a list. Response: `value` = the option string
    /// echoed verbatim (the agent treats anything else as a cancellation).
    Select,
    /// Yes/no confirmation. Response: `confirmed` = true/false.
    Confirm,
    /// Free-form text. Response: `value` = entered text.
    Input,
    /// Multi-line text editor. Response: `value` = edited text.
    Editor,
}

impl DialogMethod {
    pub fn label(&self) -> &str {
        match self {
            DialogMethod::Select => "select",
            DialogMethod::Confirm => "confirm",
            DialogMethod::Input => "input",
            DialogMethod::Editor => "editor",
        }
    }
}

/// A question/dialog PI (an extension, e.g. ask_user_question) is waiting on.
/// Rendered fullscreen by the AnswerSelector mode; the answer goes back as an
/// `extension_ui_response` frame with the same `id`.
#[derive(Clone, Debug)]
pub struct PendingDialog {
    pub id: String,
    pub method: DialogMethod,
    pub title: String,
    /// confirm: explanatory message under the title.
    pub message: Option<String>,
    /// select: raw option strings. The response MUST echo one of these
    /// verbatim — the rpc-fallback of ask_user_question parses "N. Label — desc"
    /// and treats an out-of-list value as a dismissal.
    pub options: Vec<String>,
    /// input: placeholder text.
    pub placeholder: Option<String>,
    /// editor: prefilled content.
    pub prefill: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
    ToolResult,
    Thinking,
}

impl MessageRole {
    /// Label shown in debug output.
    pub fn label(&self) -> &str {
        match self {
            MessageRole::System => "system",
            MessageRole::User => "user",
            MessageRole::Assistant => "assistant",
            MessageRole::ToolResult => "tool",
            MessageRole::Thinking => "thinking",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub status: SessionStatus,
    pub messages: Vec<Message>,
    pub scroll_position: usize,
}

impl Session {
    pub fn new_pending(id: &str) -> Self {
        Self {
            id: id.into(),
            title: String::new(),
            status: SessionStatus::Working,
            messages: vec![Message {
                role: MessageRole::System,
                content: "Connecting to PI daemon…".into(),
            }],
            scroll_position: 0,
        }
    }
}

// ── PI RPC Client ───────────────────────────────────────────────────────

/// A session entry from the history scan (sent by relay during init).
#[derive(Clone, Debug)]
pub struct SessionEntry {
    pub id: String,
    pub name: String,
    pub preview: String,
    pub timestamp: String,
    pub file: String,
    pub total_cost: f64,
    pub last_tokens: u64,
}

impl SessionEntry {
    /// Human-readable date from ISO timestamp (e.g. "2026-07-28T21:32:58.566Z" → "Jul 28 21:32").
    pub fn short_date(&self) -> String {
        // Parse ISO: 2026-07-28T21:32:58.566Z
        let ts = &self.timestamp;
        if ts.len() >= 16 {
            let month = &ts[5..7];
            let day = &ts[8..10];
            let hour = &ts[11..13];
            let min = &ts[14..16];
            let month_name = match month {
                "01" => "Jan",
                "02" => "Feb",
                "03" => "Mar",
                "04" => "Apr",
                "05" => "May",
                "06" => "Jun",
                "07" => "Jul",
                "08" => "Aug",
                "09" => "Sep",
                "10" => "Oct",
                "11" => "Nov",
                "12" => "Dec",
                _ => month,
            };
            format!("{} {} {}:{}", month_name, day, hour, min)
        } else {
            ts.chars().take(10).collect()
        }
    }

    /// Display name for the session list.
    /// Priority: name > preview > short id hash.
    pub fn display_name(&self) -> &str {
        if !self.name.is_empty() {
            return &self.name;
        }
        if !self.preview.is_empty() {
            // preview can be longer, truncate for display
            return &self.preview;
        }
        if self.id.len() >= 8 {
            &self.id[..8]
        } else {
            &self.id
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RpcState {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

/// Result of querying the model list — two-phase startup + timeout.
///
/// ```text
///          poll()
///             │
///   ┌─────────▼─────────────┐
///   │ RpcState != Connected │
///   │  → ConnectingRelay    │  (TCP handshake with relay)
///   └─────────┬─────────────┘
///             │ connected
///         ┌───▼───────────────┐
///         │!handshake_done    │
///         │ → StartingPi      │  (PI daemon booting, ~8s)
///         └───┬───────────────┘
///             │ timeout exceeded?
///       ┌─────┴──────┐
///       │ NO       YES
///       ▼          ▼
///       │      RelayUnavailable
///       ▼
///   Available(models)
/// ```
#[derive(Debug)]
pub enum ModelAvailability<'a> {
    /// TCP connection to the relay hasn't been established yet.
    ConnectingRelay { elapsed_secs: f32 },
    /// TCP connected but PI daemon hasn't responded to handshake yet.
    StartingPi { elapsed_secs: f32 },
    /// Handshake timed out — the PI relay process is not reachable.
    RelayUnavailable { elapsed_secs: f32 },
    /// We have the real model list from PI.
    Available(&'a [Model]),
}

/// How long to wait before declaring the PI relay unreachable.
pub const MODEL_HANDSHAKE_TIMEOUT_SECS: f32 = 15.0;

/// Configuration for PI RPC connection.
pub struct RpcConfig {
    pub host: String,
    pub port: u16,
    /// PI launch command for relay (informational, used in logs).
    pub pi_cmd: String,
}

impl Default for RpcConfig {
    fn default() -> Self {
        let plat = crate::platform::current();
        Self {
            host: std::env::var("PI_RPC_HOST")
                .unwrap_or_else(|_| plat.default_rpc_host().to_string()),
            port: std::env::var("PI_RPC_PORT")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(plat.default_rpc_port()),
            pi_cmd: "pi --mode rpc".to_string(),
        }
    }
}

/// Real PI RPC client communicating over TCP → pi_relay.py → `pi --mode rpc`.
///
/// Protocol: JSONL over TCP. Each line (LF-terminated) is a JSON object.
/// - We send commands on write half.
/// - We read events/responses on read half.
pub struct PiRpcClient {
    state: RpcState,
    current_model: Option<Model>,
    available_models: Vec<Model>,
    token_usage: TokenUsage,
    thinking_level: ThinkingLevel,
    current_session: Option<Session>,

    // TCP connection
    stream: Option<TcpStream>,
    read_buf: Vec<u8>,

    // Session tracking
    session_counter: u32,
    config: RpcConfig,

    // Streaming assembly: accumulate text deltas into current assistant response
    streaming_text: String,
    streaming_active: bool,
    // Track the current assistant message index for in-place updates
    assistant_msg_idx: Option<usize>,

    // Request correlation
    next_req_id: u32,

    /// True after we have received the first `get_available_models` response
    /// from PI.  Used to distinguish "still waiting" from "relay unreachable".
    models_handshake_done: bool,

    /// Current working directory (project path) — sent to relay on connect
    /// so PI is launched in the correct directory.
    project_path: Option<String>,

    /// Track whether the init message has been sent for the current connection.
    init_sent: bool,

    /// Session history — populated from relay's `init_sessions` message.
    /// Sorted newest-first, max 30 entries.
    history: Vec<SessionEntry>,

    /// Set while history is being loaded after switch_session + get_messages.
    loading_history: bool,

    /// File path of a historical session the user asked to open.  We keep this
    /// around (in addition to `loading_history`) so the `session_messages`
    /// request can be resent after a reconnect if the original send was lost
    /// because the TCP link was down at selection time.  Cleared once the
    /// `get_messages` response arrives.
    pending_session_load: Option<String>,

    /// True when the current session was loaded via relay (view mode),
    /// not via PI's switch_session.  In view mode, sending a prompt
    /// requires switch_session first so PI can handle the prompt.
    view_mode: bool,

    /// A prompt stashed while `switch_session` + `get_messages` is in flight.
    /// When the user sends a follow-up to a historical session loaded in view
    /// mode, we must first `switch_session` (so PI loads the session file),
    /// then wait for `get_messages` to finish before sending the real
    /// `prompt` command.  Without this, `send_message_smart` sees the
    /// placeholder status (Working) and fires a `follow_up` that lands in
    /// an empty queue, and the `get_messages` response overwrites the local
    /// session with historical data — the user's text briefly appears then
    /// is replaced by old messages.
    pending_prompt: Option<String>,

    /// A prompt stashed while `new_session` is being processed by PI.
    /// `start_session` sends `new_session` first (to create a fresh PI session),
    /// then waits for the response before sending the actual `prompt`.
    /// Without this, `prompt` would land as a new turn in the **existing**
    /// PI session instead of a brand-new one.
    pending_new_session_prompt: Option<String>,

    /// When true, the `switch_session` response handler skips sending
    /// `get_messages` — used by `switch_session_live()` for follow-ups
    /// where the user already sees the session and just wants to send
    /// a prompt.  Without this, `get_messages` after `switch_session`
    /// never arrives (PI bug?) and `loading_history` stays true forever,
    /// blocking the prompt from being sent.
    skip_get_messages_after_switch: bool,

    /// Instant of the very first poll() call (i.e. when connection attempts began).
    first_poll_at: Option<std::time::Instant>,

    /// Dispatcher endpoint (PI_RPC_HOST:PI_RPC_PORT at startup) — the control
    /// plane that manages per-project harnesses. Snapshotted in new() so the
    /// harness port override in `config` doesn't lose the dispatcher address.
    dispatcher_host: String,
    dispatcher_port: u16,

    /// Instant of client creation (for elapsed time logging).
    created_at: std::time::Instant,

    /// Cwd of a harness the user explicitly stopped via `stop_harness()`.
    /// When this equals `project_path`, `poll()` suppresses auto-reconnect
    /// until the user re-initiates a connection (e.g. selects the project
    /// again, which calls `connect_by_cwd`).  Without this, stopping a
    /// harness while the client is connected causes an infinite
    /// "Connection refused" retry loop.
    harness_stopped_for: Option<String>,

    /// Real-time display state — updated as streaming events arrive.
    /// Reflects what the agent is currently doing (thinking, reading, bash, etc.)
    /// rather than just the coarse SessionStatus.
    display_state: DisplayState,

    /// Extension UI dialog awaiting a user answer (e.g. ask_user_question).
    /// Set by `extension_ui_request` events, taken by the app when the
    /// AnswerSelector mode opens; the answer is sent via send_ui_response_*.
    pending_dialog: Option<PendingDialog>,

    /// Prompt text stashed while a `status-check` get_state is in flight:
    /// the user pressed Send and the app wants the daemon's REAL streaming
    /// state before deciding between the Steer/Follow-up menu and a direct
    /// prompt (the local SessionStatus may be stale after reconnects).
    pending_status_check_prompt: Option<String>,
    /// When the status check was requested (timeout fallback).
    status_check_at: Option<std::time::Instant>,
    /// Completed status check awaiting app pickup: (prompt text, agent_streaming).
    status_check_result: Option<(String, bool)>,
}

impl PiRpcClient {
    /// Create a new client (disconnected). Connect on first poll().
    pub fn new() -> Self {
        crate::discovery::start_background_discovery();
        let config = RpcConfig::default();
        let dispatcher_host = config.host.clone();
        let dispatcher_port = config.port;
        Self {
            state: RpcState::Disconnected,
            current_model: None,
            available_models: Self::default_models(),
            token_usage: TokenUsage::default(),
            thinking_level: ThinkingLevel::default(),
            current_session: None,
            stream: None,
            read_buf: Vec::with_capacity(8192),
            session_counter: 0,
            config,
            streaming_text: String::new(),
            streaming_active: false,
            assistant_msg_idx: None,
            next_req_id: 1,
            models_handshake_done: false,
            project_path: None,
            init_sent: false,
            history: Vec::new(),
            loading_history: false,
            pending_session_load: None,
            view_mode: false,
            pending_prompt: None,
            pending_new_session_prompt: None,
            skip_get_messages_after_switch: false,
            first_poll_at: None,
            created_at: std::time::Instant::now(),
            dispatcher_host,
            dispatcher_port,
            harness_stopped_for: None,
            display_state: DisplayState::Done,
            pending_dialog: None,
            pending_status_check_prompt: None,
            status_check_at: None,
            status_check_result: None,
        }
    }

    /// Time elapsed since client was created (for log timestamps).
    fn elapsed_ms(&self) -> u64 {
        self.created_at.elapsed().as_millis() as u64
    }

    /// Create with custom config (for testing or different host/port).
    pub fn with_config(config: RpcConfig) -> Self {
        let mut client = Self::new();
        client.config = config;
        client
    }

    fn default_models() -> Vec<Model> {
        vec![
            Model::new("anthropic", "claude-sonnet-4"),
            Model::new("anthropic", "claude-haiku-3.5"),
            Model::new("anthropic", "claude-opus-4"),
            Model::new("openai", "gpt-4o"),
            Model::new("openai", "gpt-4o-mini"),
            Model::new("openai", "o3-mini"),
            Model::new("google", "gemini-2.5-pro"),
            Model::new("google", "gemini-2.5-flash"),
            Model::new("meta", "llama-3.3-70b"),
            Model::new("xai", "grok-2"),
        ]
    }

    // ── Public interface (same as before, plus new methods) ──

    pub fn state(&self) -> &RpcState {
        &self.state
    }

    /// Short string describing the connection state (for diagnostic logging).
    pub fn state_description(&self) -> String {
        let s = match &self.state {
            RpcState::Connected => "Connected".into(),
            RpcState::Connecting => "Connecting".into(),
            RpcState::Disconnected => "Disconnected".into(),
            RpcState::Error(e) => format!("Error({})", e),
        };
        format!(
            "{} stream={} view_mode={}",
            s,
            self.stream.is_some(),
            self.view_mode
        )
    }
    pub fn current_model(&self) -> Option<&Model> {
        self.current_model.as_ref()
    }
    pub fn available_models(&self) -> &[Model] {
        &self.available_models
    }
    pub fn token_usage(&self) -> &TokenUsage {
        &self.token_usage
    }
    pub fn thinking_level(&self) -> ThinkingLevel {
        self.thinking_level
    }

    /// Cycle thinking level — sends `cycle_thinking_level` command.
    /// PI returns the new level in the response: {"data":{"level":"high"}}.
    /// We do NOT update self.thinking_level here — it's updated when the
    /// response arrives and is parsed in handle_response.
    pub fn cycle_thinking_level(&mut self) {
        if self.state == RpcState::Connected {
            let cmd = format!(
                r#"{{"id":"req-{}","type":"cycle_thinking_level"}}"#,
                self.next_req_id()
            );
            self.send_raw(&cmd);
        }
    }

    /// Dispatcher endpoint as `host:port` (for display in Settings UI).
    pub fn dispatcher_endpoint(&self) -> String {
        format!("{}:{}", self.dispatcher_host, self.dispatcher_port)
    }

    /// Set the displayed cost when loading a historical session.
    /// `get_session_stats` only returns data for the ACTIVE session, so when
    /// the user opens a historical session from the list we inject the cost
    /// from the SessionEntry (computed by the relay at scan time).
    pub fn set_displayed_cost(&mut self, cost: f64, last_tokens: u64) {
        self.token_usage.cost_usd = cost;
        self.token_usage.used = last_tokens;
    }
    pub fn current_session(&self) -> Option<&Session> {
        self.current_session.as_ref()
    }
    pub fn has_session(&self) -> bool {
        self.current_session.is_some()
    }
    /// True when the current session is in view mode (loaded via relay, not PI).
    pub fn is_view_mode(&self) -> bool {
        self.view_mode
    }

    /// File path of the current session (from history), if known.
    /// Used to switch PI to this session before sending a prompt.
    pub fn current_session_file(&self) -> Option<String> {
        self.pending_session_load.clone()
    }

    /// Session history from the relay's init scan (newest first).
    pub fn session_history(&self) -> &[SessionEntry] {
        &self.history
    }
    pub fn has_history(&self) -> bool {
        !self.history.is_empty()
    }

    /// Request a fresh session list from the relay.
    ///
    /// The relay sends `init_sessions` once on connect; this asks it to
    /// rescan the session dir and send an updated list.  Call after a new
    /// session is created (`start_session`) so the Dashboard shows it
    /// without needing a full reconnect.
    pub fn refresh_session_history(&mut self) {
        if self.state == RpcState::Connected {
            eprintln!(
                "[pi-rpc @{}ms] requesting session history refresh",
                self.elapsed_ms()
            );
            self.send_raw(r#"{"id":"refresh-sessions","type":"refresh_sessions"}"#);
        }
    }
    /// True while historical session messages are being loaded from relay.
    pub fn is_loading_history(&self) -> bool {
        self.loading_history
    }

    /// Real-time display state — reflects what the agent is currently doing
    /// (thinking, reading, bash, etc.) based on streaming events.
    pub fn display_state(&self) -> &DisplayState {
        &self.display_state
    }

    /// Extension UI dialog awaiting a user answer, if any.
    pub fn pending_dialog(&self) -> Option<&PendingDialog> {
        self.pending_dialog.as_ref()
    }

    /// Take the pending dialog (called when the app opens the AnswerSelector
    /// fullscreen mode). The dialog id must be kept by the caller so the
    /// answer can be sent via send_ui_response_*.
    pub fn take_pending_dialog(&mut self) -> Option<PendingDialog> {
        self.pending_dialog.take()
    }

    /// Ask the daemon for the REAL streaming state before delivering a
    /// follow-up prompt. The stashed text comes back to the app via
    /// take_status_check_result() as (text, agent_is_streaming); the app then
    /// decides between the Steer/Follow-up menu and a direct send.
    pub fn request_status_for_prompt(&mut self, text: &str) {
        if self.state != RpcState::Connected {
            // Cannot ask — preserve the pre-async behaviour: assume the agent
            // is working so the app shows the menu (it can still be cancelled).
            eprintln!(
                "[pi-rpc @{}ms] request_status_for_prompt: not connected — assuming Working",
                self.elapsed_ms()
            );
            self.status_check_result = Some((text.to_string(), true));
            return;
        }
        self.pending_status_check_prompt = Some(text.to_string());
        self.status_check_at = Some(std::time::Instant::now());
        self.send_raw(r#"{"id":"status-check","type":"get_state"}"#);
    }

    /// Take a completed status check: (prompt text, agent_is_streaming).
    pub fn take_status_check_result(&mut self) -> Option<(String, bool)> {
        self.status_check_result.take()
    }

    /// Answer an extension UI dialog with a string value (select/input/editor).
    /// For `select` the value MUST be one of the offered option strings,
    /// echoed verbatim.
    pub fn send_ui_response_value(&mut self, id: &str, value: &str) {
        eprintln!(
            "[pi-rpc @{}ms] → extension_ui_response id={} value={:?}",
            self.elapsed_ms(),
            id,
            value
        );
        let cmd = format!(
            r#"{{"type":"extension_ui_response","id":"{}","value":"{}"}}"#,
            id,
            json_escape(value)
        );
        self.send_raw(&cmd);
        self.after_dialog_answered();
    }

    /// Answer an extension UI confirm dialog.
    pub fn send_ui_response_confirmed(&mut self, id: &str, confirmed: bool) {
        eprintln!(
            "[pi-rpc @{}ms] → extension_ui_response id={} confirmed={}",
            self.elapsed_ms(),
            id,
            confirmed
        );
        let cmd = format!(
            r#"{{"type":"extension_ui_response","id":"{}","confirmed":{}}}"#,
            id, confirmed
        );
        self.send_raw(&cmd);
        self.after_dialog_answered();
    }

    /// Dismiss an extension UI dialog (extension receives undefined/false).
    pub fn send_ui_response_cancelled(&mut self, id: &str) {
        eprintln!(
            "[pi-rpc @{}ms] → extension_ui_response id={} cancelled=true",
            self.elapsed_ms(),
            id
        );
        let cmd = format!(
            r#"{{"type":"extension_ui_response","id":"{}","cancelled":true}}"#,
            id
        );
        self.send_raw(&cmd);
        self.after_dialog_answered();
    }

    /// After a dialog is answered the agent resumes work — update the
    /// display state and session status immediately (streaming events will
    /// refine it shortly).
    fn after_dialog_answered(&mut self) {
        self.display_state = DisplayState::Thinking;
        self.pending_dialog = None;
        if let Some(ref mut s) = self.current_session {
            if s.status == SessionStatus::WaitingUserInput {
                s.status = SessionStatus::Working;
            }
        }
    }

    /// Load session messages from file via relay (relay reads .jsonl directly).
    /// Used in "view mode" — fast, no PI involvement, but no accurate
    /// token/cost data (only relay-computed totals from the JSONL file).
    pub fn load_session_messages(&mut self, file_path: &str) {
        eprintln!(
            "[pi-rpc @{}ms] load_session_messages (view): file='{}' state={:?} loading_history={} pending_load={:?} view_mode={}",
            self.elapsed_ms(), file_path, self.state, self.loading_history, self.pending_session_load, self.view_mode
        );
        // Also log to file for Anbernic debugging
        let _ = std::fs::OpenOptions::new()
            .create(true).append(true).open("/tmp/pilink_debug.log")
            .and_then(|mut f| writeln!(f, "[pi-rpc @{}ms] load_session_messages: file='{}' state={:?} loading_history={} pending_load={:?} view_mode={}",
                self.elapsed_ms(), file_path, self.state, self.loading_history, self.pending_session_load, self.view_mode));

        self.view_mode = true;

        self.pending_session_load = Some(file_path.to_string());
        self.display_state = DisplayState::LoadingHistory;

        self.session_counter += 1;
        let id = format!("sess-{:04}", self.session_counter);
        self.current_session = Some(Session {
            id,
            title: file_path.chars().take(8).collect(),
            status: SessionStatus::Working,
            messages: vec![Message {
                role: MessageRole::System,
                content: "Loading session…".into(),
            }],
            scroll_position: 0,
        });

        // Always send the request if connected.  `loading_history` is a UI
        // indicator (controls "Loading session…" display) and must NOT block
        // request sending — otherwise a failed load leaves loading_history=true
        // forever, and reconnect can't resend because the check fails.
        // If a previous load is still in flight, its response will be ignored
        // as stale (loading_history will be false by then).
        if self.state == RpcState::Connected {
            self.send_session_messages_request(file_path);
        } else {
            eprintln!(
                "[pi-rpc @{}ms] load_session_messages: NOT sending request — state={:?} (will retry on reconnect)",
                self.elapsed_ms(), self.state
            );
        }
    }

    fn send_session_messages_request(&mut self, file_path: &str) {
        let escaped = json_escape(file_path);
        let req_id = self.next_req_id();
        let cmd = format!(
            r#"{{"id":"req-{}","type":"session_messages","file":"{}"}}"#,
            req_id, escaped
        );
        eprintln!(
            "[pi-rpc @{}ms] session_messages request: id=req-{} file='{}'",
            self.elapsed_ms(),
            req_id,
            file_path
        );
        // Also log to file for Anbernic debugging
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/pilink_debug.log")
            .and_then(|mut f| {
                writeln!(
                    f,
                    "[pi-rpc @{}ms] session_messages request: id=req-{} file='{}'",
                    self.elapsed_ms(),
                    req_id,
                    file_path
                )
            });
        self.send_raw(&cmd);
        self.loading_history = true;
    }

    /// Switch PI to a historical session (like /resume in CLI).
    /// After switching, get_messages + get_session_stats return data for
    /// the loaded session, giving us accurate token/cost in the header.
    pub fn switch_session(&mut self, session_path: &str) {
        if self.state != RpcState::Connected {
            return;
        }
        self.view_mode = false;
        let escaped = json_escape(session_path);
        let cmd = format!(
            r#"{{"id":"req-{}","type":"switch_session","sessionPath":"{}"}}"#,
            self.next_req_id(),
            escaped
        );
        self.send_raw(&cmd);
        // After switch_session response, we'll send get_messages + get_session_stats.
        // Stash path so the response handler knows to follow up.
        self.pending_session_load = Some(session_path.to_string());
        self.loading_history = true;
        self.display_state = DisplayState::LoadingHistory;

        // Placeholder
        self.session_counter += 1;
        let id = format!("sess-{:04}", self.session_counter);
        self.current_session = Some(Session {
            id,
            title: session_path.chars().take(8).collect(),
            status: SessionStatus::Working,
            messages: vec![Message {
                role: MessageRole::System,
                content: "Loading session…".into(),
            }],
            scroll_position: 0,
        });
    }

    /// Switch PI to a session for sending a follow-up prompt.
    /// Unlike `switch_session`, this does NOT request `get_messages` after
    /// the switch — the user already sees the session content and just
    /// wants to send a prompt.  `loading_history` is cleared immediately
    /// so `send_message_smart` can dispatch the prompt without waiting.
    ///
    /// This works around a bug where `get_messages` after `switch_session`
    /// never arrives, leaving `loading_history=true` forever and blocking
    /// the prompt from being sent.
    pub fn switch_session_live(&mut self, session_path: &str) {
        if self.state != RpcState::Connected {
            return;
        }
        self.view_mode = false;
        self.skip_get_messages_after_switch = true;
        let escaped = json_escape(session_path);
        let cmd = format!(
            r#"{{"id":"req-{}","type":"switch_session","sessionPath":"{}"}}"#,
            self.next_req_id(),
            escaped
        );
        self.send_raw(&cmd);
        self.pending_session_load = Some(session_path.to_string());
        // Do NOT set loading_history = true — we want send_message_smart
        // to send the prompt immediately after this call.
        self.display_state = DisplayState::LoadingHistory;

        // If the session is already loaded (user was viewing it and is now
        // sending a follow-up), keep it — don't replace with an empty one.
        // Just ensure status is Done so send_message_smart routes as prompt.
        // Only create a minimal placeholder when there's no session at all.
        if self.current_session.is_none() {
            self.session_counter += 1;
            let id = format!("sess-{:04}", self.session_counter);
            self.current_session = Some(Session {
                id,
                title: session_path.chars().take(8).collect(),
                status: SessionStatus::Done,
                messages: vec![],
                scroll_position: 0,
            });
        } else if let Some(ref mut session) = self.current_session {
            // Ensure status is Done so send_message_smart sends `prompt`
            // (not `follow_up`).
            session.status = SessionStatus::Done;
        }
    }

    /// Set model — sends `set_model` command to PI daemon.
    /// Does NOT reset token_usage — PI accumulates tokens/cost across model
    /// switches, and we refresh them via get_session_stats after each switch.
    pub fn set_model(&mut self, model: Model) {
        self.current_model = Some(model.clone());
        if self.state == RpcState::Connected {
            let cmd = format!(
                r#"{{"id":"req-{}","type":"set_model","provider":"{}","modelId":"{}"}}"#,
                self.next_req_id(),
                model.provider,
                model.model
            );
            self.send_raw(&cmd);
            // Re-request state for contextWindow + stats for accumulated tokens/cost.
            self.send_raw(r#"{"id":"model-refresh","type":"get_state"}"#);
            self.send_raw(r#"{"id":"model-stats","type":"get_session_stats"}"#);
        }
    }

    /// Start a new session with the given prompt.
    ///
    /// Sends `new_session` first (so PI creates a fresh session file), then
    /// stashes the prompt in `pending_new_session_prompt`. When PI responds
    /// to `new_session`, `handle_response` picks up the stashed prompt and
    /// sends it as `prompt` — which then lands in the **new** session, not
    /// the previous one.
    pub fn start_session(&mut self, prompt: &str) {
        // Starting a live session cancels any pending historical-session load.
        self.pending_session_load = None;
        self.loading_history = false;
        self.view_mode = false;
        self.pending_prompt = None;

        // Auto-connect if needed
        if self.state != RpcState::Connected {
            self.try_connect();
            if self.state != RpcState::Connected {
                // Create a session showing the error
                self.session_counter += 1;
                let id = format!("sess-{:04}", self.session_counter);
                self.current_session = Some(Session {
                    id,
                    title: prompt.chars().take(60).collect(),
                    status: SessionStatus::Done,
                    messages: vec![
                        Message {
                            role: MessageRole::User,
                            content: prompt.to_string(),
                        },
                        Message {
                            role: MessageRole::System,
                            content: format!(
                                "Cannot connect to PI daemon: {}",
                                match &self.state {
                                    RpcState::Error(e) => e.as_str(),
                                    _ => "unknown error",
                                }
                            ),
                        },
                    ],
                    scroll_position: 0,
                });
                return;
            }
        }

        self.session_counter += 1;
        let id = format!("sess-{:04}", self.session_counter);
        let title = if prompt.len() > 60 {
            format!("{}…", truncate_at_char_boundary(prompt, 57))
        } else {
            prompt.to_string()
        };

        self.current_session = Some(Session {
            id,
            title,
            status: SessionStatus::Working,
            messages: vec![
                Message {
                    role: MessageRole::User,
                    content: prompt.to_string(),
                },
                Message {
                    role: MessageRole::Assistant,
                    content: String::new(),
                },
            ],
            scroll_position: 0,
        });
        self.streaming_text.clear();
        self.streaming_active = false;
        self.assistant_msg_idx = Some(1); // index of the assistant message we'll append to
        self.display_state = DisplayState::Thinking; // agent is about to start working

        // Send `new_session` first — PI must create a fresh session file
        // before we send the `prompt`.  The prompt is stashed in
        // `pending_new_session_prompt` and dispatched by `handle_response`
        // once PI confirms the new session.
        self.pending_new_session_prompt = Some(prompt.to_string());
        let cmd = format!(
            r#"{{"id":"req-{}","type":"new_session"}}"#,
            self.next_req_id()
        );
        eprintln!(
            "[pi-rpc @{}ms] start_session: sending new_session (prompt={} chars)",
            self.elapsed_ms(),
            prompt.len()
        );
        self.send_raw(&cmd);
    }

    /// Send a steer message to the currently running agent.
    ///
    /// Steer delivers the message after the current turn's tool calls but
    /// before the next LLM call — effectively redirecting the agent mid-task.
    /// Only meaningful when the agent is in Working state.
    pub fn send_steer(&mut self, content: &str) {
        if self.current_session.is_none() || self.state != RpcState::Connected {
            return;
        }

        // Add user message locally (shown as a steer in the UI)
        if let Some(ref mut session) = self.current_session {
            session.messages.push(Message {
                role: MessageRole::User,
                content: format!("[steer] {}", content),
            });
        }

        let escaped = json_escape(content);
        let cmd = format!(
            r#"{{"id":"req-{}","type":"steer","message":"{}"}}"#,
            self.next_req_id(),
            escaped
        );
        self.send_raw(&cmd);
    }

    /// Send a follow-up message in the current session.
    pub fn send_message(&mut self, content: &str) {
        if self.current_session.is_none() || self.state != RpcState::Connected {
            return;
        }

        // Add user message locally
        if let Some(ref mut session) = self.current_session {
            session.messages.push(Message {
                role: MessageRole::User,
                content: content.to_string(),
            });
            // Add empty assistant placeholder for streaming
            session.messages.push(Message {
                role: MessageRole::Assistant,
                content: String::new(),
            });
            self.assistant_msg_idx = Some(session.messages.len() - 1);
            session.status = SessionStatus::Working;
        }

        self.streaming_text.clear();
        self.streaming_active = false;

        let escaped = json_escape(content);
        let cmd = format!(
            r#"{{"id":"req-{}","type":"follow_up","message":"{}"}}"#,
            self.next_req_id(),
            escaped
        );
        self.send_raw(&cmd);
    }

    /// Send a new turn `prompt` into the **existing** session.
    ///
    /// Unlike `start_session` (which replaces the local Session with a fresh
    /// one), this appends the user message + an empty assistant placeholder to
    /// the current session and sends a `prompt` command.  Use this when the
    /// agent is already settled (Done / WaitingUserInput) and the user sends a
    /// follow-up message: PI treats `prompt` as a new turn in the same
    /// session, whereas `follow_up` would just enqueue the message (and, with
    /// the agent already settled, nothing ever drains the queue — see the bug
    /// "repeat input never processed").
    pub fn send_prompt(&mut self, content: &str) {
        if self.current_session.is_none() || self.state != RpcState::Connected {
            return;
        }

        if let Some(ref mut session) = self.current_session {
            session.messages.push(Message {
                role: MessageRole::User,
                content: content.to_string(),
            });
            session.messages.push(Message {
                role: MessageRole::Assistant,
                content: String::new(),
            });
            self.assistant_msg_idx = Some(session.messages.len() - 1);
            session.status = SessionStatus::Working;
        }

        self.streaming_text.clear();
        self.streaming_active = false;
        self.display_state = DisplayState::Thinking; // new turn starting

        let escaped = json_escape(content);
        let cmd = format!(
            r#"{{"id":"req-{}","type":"prompt","message":"{}"}}"#,
            self.next_req_id(),
            escaped
        );
        self.send_raw(&cmd);
    }

    /// Send a message intelligently based on current session status.
    ///
    /// - If the agent is idle (Done / WaitingUserInput) → sends as `prompt`
    ///   (starts a new turn immediately in the SAME session via `send_prompt`).
    ///   We must NOT use `follow_up` here: PI only delivers a queued follow_up
    ///   after the current turn completes, so once the agent is already
    ///   settled the message would sit in the queue forever (the
    ///   "repeat-input-never-processed" bug).
    /// - If the agent is working → sends as `follow_up` (queued, delivered
    ///   after the current task completes).
    /// - If `loading_history` is true (switch_session + get_messages in
    ///   flight) → stashes the prompt in `pending_prompt` and dispatches it
    ///   after the historical messages arrive.  Without this, the user's
    ///   text briefly appears then is replaced by old session data.
    pub fn send_message_smart(&mut self, content: &str) {
        // If a historical session load is in flight, defer the prompt.
        // switch_session sets status=Working (placeholder), which would
        // incorrectly route to follow_up; and even send_prompt would add
        // the message to the placeholder session that is about to be
        // overwritten by handle_get_messages_response.
        if self.loading_history {
            eprintln!(
                "[pi-rpc @{}ms] send_message_smart: loading_history=true — stashing prompt ({} chars)",
                self.elapsed_ms(), content.len()
            );
            self.pending_prompt = Some(content.to_string());
            return;
        }

        let status = self.current_session.as_ref().map(|s| s.status.clone());
        match status {
            Some(SessionStatus::Done) | Some(SessionStatus::WaitingUserInput) | None => {
                // Agent is idle — start a new turn.
                if self.current_session.is_some() {
                    // Existing session: send `prompt` to begin a new turn in
                    // the same PI session (NOT follow_up — see method doc).
                    self.send_prompt(content);
                } else {
                    // No session at all — start a fresh one.
                    self.start_session(content);
                }
            }
            Some(SessionStatus::Working) => {
                // Agent is busy — queue as follow_up for after this turn.
                self.send_message(content);
            }
        }
    }

    /// Abort the current operation.
    pub fn cancel(&mut self) {
        if self.state == RpcState::Connected {
            self.send_raw(r#"{"type":"abort"}"#);
        }
        self.finalize_streaming();
        self.display_state = DisplayState::Cancelled;
        if let Some(ref mut session) = self.current_session {
            session.status = SessionStatus::Done;
        }
    }

    /// Close current session and abort any running operation.
    pub fn close_session(&mut self) {
        self.cancel();
        self.current_session = None;
        self.view_mode = false;
        self.pending_prompt = None;
        self.streaming_text.clear();
        self.streaming_active = false;
        self.assistant_msg_idx = None;
        self.pending_session_load = None;
        self.loading_history = false;
    }

    /// Detach from the current session WITHOUT aborting the agent turn.
    ///
    /// Used when switching projects: the PI agent keeps working on the Mac
    /// (persistent harness) whether or not a client is attached, so the
    /// switch must NOT send `abort` to the old harness — only local display
    /// state is finalized and cleared. The old harness keeps streaming into
    /// the void; on reattach live events resume via the persistent
    /// subscription in the relay.
    pub fn detach_session(&mut self) {
        self.finalize_streaming();
        self.current_session = None;
        self.view_mode = false;
        self.pending_prompt = None;
        self.streaming_text.clear();
        self.streaming_active = false;
        self.assistant_msg_idx = None;
        self.pending_session_load = None;
        self.loading_history = false;
    }

    /// Handshake status for the UI. Two-phase startup:
    ///
    ///   1. ConnectingRelay — TCP handshake with relay (fast, <1s on local)
    ///   2. StartingPi — PI daemon booting after TCP connects (~5-10s)
    ///   3. RelayUnavailable — timeout elapsed, nothing reachable
    ///   4. Available(models) — models received
    pub fn model_availability(&self) -> ModelAvailability<'_> {
        if self.models_handshake_done {
            return ModelAvailability::Available(&self.available_models);
        }
        let elapsed = self
            .first_poll_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        if elapsed > MODEL_HANDSHAKE_TIMEOUT_SECS {
            ModelAvailability::RelayUnavailable {
                elapsed_secs: elapsed,
            }
        } else if matches!(self.state, RpcState::Connected) {
            // TCP connected but PI hasn't responded yet → PI daemon is starting
            ModelAvailability::StartingPi {
                elapsed_secs: elapsed,
            }
        } else {
            // TCP still connecting → relay phase
            ModelAvailability::ConnectingRelay {
                elapsed_secs: elapsed,
            }
        }
    }

    /// Poll — read events from PI daemon, dispatch to session state.
    /// Call this every frame from the UI loop.
    pub fn poll(&mut self) {
        // Capture timestamp of the first poll so UI can display "how long we've been trying"
        if self.first_poll_at.is_none() {
            self.first_poll_at = Some(std::time::Instant::now());
        }

        // Status-check timeout: if the daemon didn't answer the get_state in
        // time, fall back to the local status so Send never hangs.
        if self.pending_status_check_prompt.is_some() {
            let timed_out = self
                .status_check_at
                .map(|t| t.elapsed() > std::time::Duration::from_secs(2))
                .unwrap_or(true);
            if timed_out {
                let text = self.pending_status_check_prompt.take().unwrap();
                let streaming = self
                    .current_session
                    .as_ref()
                    .map(|s| s.status == SessionStatus::Working)
                    .unwrap_or(false);
                eprintln!(
                    "[pi-rpc @{}ms] status-check TIMEOUT — falling back to local status (streaming={})",
                    self.elapsed_ms(),
                    streaming
                );
                self.status_check_result = Some((text, streaming));
            }
        }

        // Auto-connect on first poll or auto-reconnect if dropped. In
        // multi-harness mode we only auto-connect once a project path is set
        // (connect_by_cwd sets it + points config at the harness port); on a
        // fresh startup with no project selected we stay idle so we don't
        // hammer the legacy default relay.
        match self.state {
            RpcState::Disconnected if self.project_path.is_some() => {
                // If the user explicitly stopped the harness for this
                // project, don't hammer the relay — stay disconnected until
                // the user reconnects manually (connect_by_cwd / Enter on
                // the project selector).
                if self.harness_stopped_for.as_ref() == self.project_path.as_ref() {
                    return;
                }
                self.try_connect();
                if self.state == RpcState::Connected {
                    // Send init message to relay with the project path (cwd)
                    self.send_init_message();
                    self.init_sent = true;

                    // Notify a *live* session that we reconnected.  Don't pollute
                    // a historical-session view (pending load) with this banner.
                    if self.pending_session_load.is_none() {
                        if let Some(ref mut s) = self.current_session {
                            s.messages.push(Message {
                                role: MessageRole::System,
                                content: "✓ Connected to PI daemon".into(),
                            });
                        }
                    }
                    // Request current state and available models from PI
                    eprintln!(
                        "[pi-rpc @{}ms] sending handshake: get_available_models + get_state",
                        self.elapsed_ms()
                    );
                    self.send_raw(&format!(
                        r#"{{"id":"init-models","type":"get_available_models"}}"#
                    ));
                    self.send_raw(&format!(r#"{{"id":"init-state","type":"get_state"}}"#));

                    // Resend a pending historical-session load whose original
                    // request was lost when the previous link dropped.
                    if let Some(file) = self.pending_session_load.clone() {
                        eprintln!("[pi-rpc @{}ms] reconnect (Disconnected→Connected): resending load_session_messages: file='{}'",
                                  self.elapsed_ms(), file);
                        self.load_session_messages(&file);
                    }
                }
                return;
            }
            RpcState::Error(_) => {
                // Retry connection after error.  We retry not only when a live
                // session is running but also whenever a project path is set —
                // e.g. right after switching projects the relay may not have
                // returned to accept() yet, so the first reconnect can be
                // refused and we must keep retrying until it comes back.
                if self.current_session.is_some() || self.project_path.is_some() {
                    // If the user explicitly stopped the harness for this
                    // project, don't keep retrying — wait for a manual
                    // reconnect.
                    if self.harness_stopped_for.as_ref() == self.project_path.as_ref() {
                        return;
                    }
                    self.try_connect();
                    if self.state == RpcState::Connected {
                        self.send_init_message();
                        self.init_sent = true;
                        if self.pending_session_load.is_none() {
                            if let Some(ref mut s) = self.current_session {
                                s.messages.push(Message {
                                    role: MessageRole::System,
                                    content: "✓ Connected to PI daemon".into(),
                                });
                            }
                        }
                        self.send_raw(&format!(
                            r#"{{"id":"init-models","type":"get_available_models"}}"#
                        ));
                        self.send_raw(&format!(r#"{{"id":"init-state","type":"get_state"}}"#));
                        if let Some(file) = self.pending_session_load.clone() {
                            eprintln!("[pi-rpc @{}ms] reconnect (Error→Connected): resending load_session_messages: file='{}'",
                                      self.elapsed_ms(), file);
                            self.load_session_messages(&file);
                        }
                    }
                }
                return;
            }
            _ => {}
        }

        // Non-blocking read from TCP stream
        let stream = match self.stream.as_mut() {
            Some(s) => s,
            None => return,
        };

        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => {
                    // Connection closed by peer
                    eprintln!("[pi-rpc @{}ms] Connection closed by relay (loading_history={}, pending_load={})",
                              self.elapsed_ms(), self.loading_history,
                              self.pending_session_load.as_deref().unwrap_or("none"));
                    let _ = std::fs::OpenOptions::new()
                        .create(true).append(true).open("/tmp/pilink_debug.log")
                        .and_then(|mut f| writeln!(f, "[pi-rpc @{}ms] Connection CLOSED by relay! loading_history={} pending_load={:?}",
                            self.elapsed_ms(), self.loading_history, self.pending_session_load));
                    self.state = RpcState::Disconnected;
                    self.stream = None;
                    self.init_sent = false;
                    // Any in-flight session_messages request is lost with the
                    // TCP link — let the reconnect path resend it.
                    self.loading_history = false;
                    return;
                }
                Ok(n) => {
                    self.read_buf.extend_from_slice(&buf[..n]);
                }
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break; // No more data available
                }
                Err(e) => {
                    eprintln!(
                        "[pi-rpc @{}ms] Read error: {} (loading_history={}, pending_load={})",
                        self.elapsed_ms(),
                        e,
                        self.loading_history,
                        self.pending_session_load.as_deref().unwrap_or("none")
                    );
                    self.state = RpcState::Error(format!("Read error: {}", e));
                    self.stream = None;
                    self.loading_history = false;
                    return;
                }
            }
        }

        // Process complete JSONL lines from buffer
        self.process_lines();
    }

    // ── Connection ──

    /// Set the working directory for PI — called when a project is selected.
    ///
    /// The relay forks exactly one PI child per TCP connection, using the `cwd`
    /// from the `init` message, and scans that cwd's sessions once on connect.
    /// Switching projects therefore requires dropping the current connection so
    /// the relay kills the old PI, returns to `accept()`, and the next reconnect
    /// sends a fresh `init` (new cwd) → relay forks a new PI and emits a new
    /// `init_sessions`.  Without this reconnect the dashboard stays stuck on
    /// the previous project's (now stale/empty) session list.
    pub fn set_project_path(&mut self, path: Option<String>) {
        if self.project_path != path {
            // Abort any running session and clear its state.
            self.close_session();
            // Drop the TCP stream so the relay recycles (EOF → kill PI → accept).
            self.stream = None;
            self.read_buf.clear();
            self.state = RpcState::Disconnected;
            self.init_sent = false;
            // A brand-new PI process will boot — re-run the model handshake and
            // restart the connection-timeout window used by `model_availability`.
            self.models_handshake_done = false;
            self.first_poll_at = None;
            // Clear the explicit-stop marker: the user is switching projects,
            // so any prior stop intent is stale.
            self.harness_stopped_for = None;
            self.project_path = path;
            self.history.clear(); // refilled by the relay's next init_sessions
        }
    }

    // ── Multi-harness via dispatcher ────────────────────────────────────
    //
    //  The app talks to ONE dispatcher (PI_RPC_HOST:PI_RPC_PORT, snapshotted as
    //  dispatcher_host/port) which manages per-project persistent relays.
    //  connect_by_cwd asks the dispatcher for a harness port, then connects to
    //  <dispatcher_host>:<port> for RPC. The dispatcher is REQUIRED — if it is
    //  not running the app shows the user an error ("start the dispatcher")
    //  and does NOT spawn anything itself.

    /// One-shot dispatcher query: send a JSON command, read one JSONL response.
    /// Returns the parsed response object, or None if the dispatcher is
    /// unreachable / times out.
    fn dispatcher_rpc(&self, cmd: &str) -> Option<String> {
        use std::io::{Read, Write};
        // Prefer the mDNS-discovered dispatcher host over the configured one
        // (PI_RPC_HOST / platform default), so the daemon is found even when
        // the Mac's IP changed. Result is process-global and cached.
        let host =
            crate::discovery::discovered_host().unwrap_or_else(|| self.dispatcher_host.clone());
        let mut s = TcpStream::connect_timeout(
            &format!("{}:{}", host, self.dispatcher_port).parse().ok()?,
            Duration::from_secs(3),
        )
        .ok()?;
        s.set_read_timeout(Some(Duration::from_secs(15))).ok();
        s.set_write_timeout(Some(Duration::from_secs(2))).ok();
        s.write_all((cmd.to_string() + "\n").as_bytes()).ok()?;
        let mut buf = Vec::with_capacity(512);
        let mut chunk = [0u8; 4096];
        loop {
            match s.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.contains(&b'\n') {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let nl = buf.iter().position(|&b| b == b'\n').unwrap_or(buf.len());
        String::from_utf8(buf[..nl].to_vec()).ok()
    }

    /// Ask the dispatcher for a running harness for `cwd`. Returns the port
    /// (and status) if the dispatcher answered with a live harness.
    fn dispatcher_harness_request(&self, cwd: &str) -> Option<(u16, String)> {
        let escaped = json_escape(cwd);
        let req = format!(r#"{{"type":"harness_request","cwd":"{}"}}"#, escaped);
        let resp = self.dispatcher_rpc(&req)?;
        // Expect {"type":"harness_info","cwd":...,"port":NNNN,"status":"running",...}
        if json_str_field(&resp, "type").as_deref() != Some("harness_info") {
            return None;
        }
        let port = json_num_field(&resp, "port")? as u16;
        let status = json_str_field(&resp, "status").unwrap_or_default();
        if port == 0 {
            return None;
        }
        Some((port, status))
    }

    /// Point this client at the mDNS-discovered dispatcher host, if found.
    /// Discovery runs once in the background (started in `new()`); we wait a
    /// short while here so the first connect uses the discovered address
    /// instead of a possibly-stale configured one (PI_RPC_HOST / default).
    fn apply_discovery(&mut self) {
        let Some(host) = crate::discovery::await_discovered_host(Duration::from_millis(3200))
        else {
            return;
        };
        if self.dispatcher_host != host {
            eprintln!("[discovery] using mDNS-discovered dispatcher host {}", host);
            self.dispatcher_host = host.clone();
            self.config.host = host;
        }
    }

    /// Connect to the harness for `cwd`. Asks the dispatcher (which spawns the
    /// per-project persistent relay if needed) for a port, then connects to
    /// `<dispatcher_host>:<port>` for RPC. If the dispatcher is unreachable the
    /// client is put into an error state with a message telling the user to
    /// start the dispatcher — the app never spawns relays itself.
    pub fn connect_by_cwd(&mut self, cwd: &str) {
        self.apply_discovery();
        let cwd = Self::expand_tilde(cwd);

        // Fast path: if we're already connected to this exact project,
        // skip the entire reconnect cycle (dispatcher query + TCP teardown
        // + reconnect).  This avoids a multi-second UI freeze when the user
        // returns to ProjectSelector and re-selects the same project — the
        // existing relay link is still alive and the session history is
        // already populated.
        if self.project_path.as_deref() == Some(cwd.as_str())
            && matches!(self.state, RpcState::Connected)
        {
            eprintln!("[harness] already connected to {}, skipping reconnect", cwd);
            return;
        }

        // 1. Ask the dispatcher for a harness port (it spawns one if needed).
        let (port, host) = match self.dispatcher_harness_request(&cwd) {
            Some((p, status)) => {
                eprintln!(
                    "[harness] dispatcher gave port {} (status {}) for {}",
                    p, status, cwd
                );
                (p, self.dispatcher_host.clone())
            }
            None => {
                eprintln!(
                    "[harness] dispatcher unreachable at {}:{}",
                    self.dispatcher_host, self.dispatcher_port
                );
                self.state = RpcState::Error(format!(
                    "PI dispatcher not running at {}:{} — start it: python3 _stage/relay/pi_dispatcher.py --port {}",
                    self.dispatcher_host, self.dispatcher_port, self.dispatcher_port
                ));
                return;
            }
        };

        // 2. Point the client at the harness and connect.
        //
        // Detach (NOT close): the previous project's agent turn must keep
        // running on the Mac — sending `abort` here would kill an in-flight
        // turn on the old project every time the user switches projects.
        self.detach_session();
        self.stream = None;
        self.read_buf.clear();
        self.init_sent = false;
        self.models_handshake_done = false;
        self.first_poll_at = None;
        self.history.clear();
        self.project_path = Some(cwd.clone());
        // Clear the explicit-stop marker: the user is (re)connecting to
        // this project, so reconnect-after-stop is expected again.
        self.harness_stopped_for = None;
        self.config.host = host.clone();
        self.config.port = port;

        let addr_str = format!("{}:{}", host, port);
        let addr = match addr_str.parse() {
            Ok(a) => a,
            Err(_) => {
                self.state = RpcState::Error(format!("bad harness addr {}", addr_str));
                return;
            }
        };
        match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(stream) => {
                stream.set_nonblocking(true).ok();
                stream
                    .set_read_timeout(Some(Duration::from_millis(10)))
                    .ok();
                stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
                self.stream = Some(stream);
                self.state = RpcState::Connected;
                eprintln!("[harness] connected to harness for {} at {}", cwd, addr_str);
                let _ = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open("/tmp/pilink_debug.log")
                    .and_then(|mut f| {
                        writeln!(
                            f,
                            "[pi-rpc @{}ms] TCP CONNECTED to {}",
                            self.elapsed_ms(),
                            addr_str
                        )
                    });
                self.send_init_message();
                self.init_sent = true;
                self.send_raw(r#"{"id":"init-models","type":"get_available_models"}"#);
                self.send_raw(r#"{"id":"init-state","type":"get_state"}"#);
                self.send_raw(r#"{"id":"init-stats","type":"get_session_stats"}"#);
            }
            Err(e) => {
                eprintln!("[harness] connect to {} failed: {}", addr_str, e);
                self.state = RpcState::Error(format!("connect harness: {}", e));
            }
        }
    }

    /// Stop a harness by asking the dispatcher to stop it.
    ///
    /// Also records the normalized cwd in `harness_stopped_for` so that
    /// `poll()` won't auto-reconnect to this project after the relay kills
    /// the (now-dead) TCP link — preventing the infinite
    /// "Connection refused" retry loop.
    pub fn stop_harness(&mut self, cwd: &str) {
        let escaped = json_escape(cwd);
        let req = format!(r#"{{"type":"harness_stop","cwd":"{}"}}"#, escaped);
        if self.dispatcher_rpc(&req).is_some() {
            eprintln!("[harness] dispatcher stopped harness for {}", cwd);
            // Mark this project as explicitly stopped. Normalize (~ →
            // $HOME) so it matches the expanded `project_path` that
            // `connect_by_cwd` stores.
            self.harness_stopped_for = Some(Self::expand_tilde(cwd));
        }
    }

    /// Query the dispatcher for a harness's status ("running"/"absent"/...).
    /// Returns None if the dispatcher is unreachable.
    pub fn harness_status(&self, cwd: &str) -> Option<String> {
        let escaped = json_escape(cwd);
        let req = format!(r#"{{"type":"harness_status","cwd":"{}"}}"#, escaped);
        let resp = self.dispatcher_rpc(&req)?;
        if json_str_field(&resp, "type").as_deref() == Some("harness_info") {
            json_str_field(&resp, "status")
        } else {
            None
        }
    }

    /// Ask the dispatcher for ALL harnesses' status in one round-trip.
    /// Returns a list of (cwd, status) pairs, or None if the dispatcher is
    /// unreachable.
    pub fn dispatcher_harness_list(&self) -> Option<Vec<(String, String)>> {
        let resp = self.dispatcher_rpc(r#"{"type":"harness_list"}"#)?;
        if json_str_field(&resp, "type").as_deref() != Some("harness_list") {
            return None;
        }
        // Parse the "entries":[{...}] array using the existing helpers.
        let Some(arr) = json_extract_array_raw(&resp, "entries") else {
            return Some(Vec::new());
        };
        let mut out = Vec::new();
        for entry in split_json_array(&arr) {
            let cwd = json_str_field(&entry, "cwd").unwrap_or_default();
            let status = json_str_field(&entry, "status").unwrap_or_default();
            if !cwd.is_empty() {
                out.push((cwd, status));
            }
        }
        Some(out)
    }

    /// Validate whether a directory path exists on the dispatcher host.
    ///
    /// Sends a `path_validate` command to the dispatcher (which checks
    /// `os.path.isdir` on the host filesystem). Returns `Some(true)` if the
    /// directory exists, `Some(false)` if it does not, `None` if the
    /// dispatcher is unreachable.
    pub fn validate_path(&self, path: &str) -> Option<bool> {
        let escaped = json_escape(path);
        let req = format!(r#"{{"type":"path_validate","path":"{}"}}"#, escaped);
        let resp = self.dispatcher_rpc(&req)?;
        if json_str_field(&resp, "type").as_deref() != Some("path_valid") {
            return None;
        }
        // Parse "exists" field — need Option<bool> because the existing
        // json_bool_field defaults to false (ambiguous with real false).
        let pattern = "\"exists\"";
        let pos = resp.find(pattern)?;
        let after = &resp[pos + pattern.len()..];
        let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
        if after_colon.starts_with("true") {
            Some(true)
        } else if after_colon.starts_with("false") {
            Some(false)
        } else {
            None
        }
    }

    /// Ask the dispatcher to scan PI agent session storage for known
    /// working directories.  Returns a list of absolute paths (most recent
    /// first), or `None` if the dispatcher is unreachable.
    pub fn fetch_project_dirs(&self) -> Option<Vec<String>> {
        let resp = self.dispatcher_rpc(r#"{"type":"project_dirs"}"#)?;
        if json_str_field(&resp, "type").as_deref() != Some("project_dirs") {
            return None;
        }
        // Parse "dirs":["/path1","/path2",...]
        Some(json_str_array_from(&resp, "dirs"))
    }

    /// Send an init JSON message to the relay with the project cwd.
    /// This must arrive BEFORE the relay forks PI so it can set working dir.
    /// Expand a leading `~` to $HOME, leaving the rest of the path unchanged.
    fn expand_tilde(path: &str) -> String {
        if path.starts_with("~/") || path == "~" {
            if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
                return path.replacen('~', &home, 1);
            }
        }
        path.to_string()
    }

    fn send_init_message(&mut self) {
        if let Some(ref path) = self.project_path {
            let expanded = Self::expand_tilde(path);
            let msg = format!(r#"{{"type":"init","cwd":"{}"}}"#, json_escape(&expanded));
            eprintln!(
                "[pi-rpc @{}ms] Sending init: cwd={}",
                self.elapsed_ms(),
                expanded
            );
            self.send_raw(&msg);
        }
    }

    fn try_connect(&mut self) {
        use std::net::ToSocketAddrs;
        let addr_str = format!("{}:{}", self.config.host, self.config.port);
        eprintln!(
            "[pi-rpc @{}ms] Connecting to {}…",
            self.elapsed_ms(),
            addr_str
        );

        // Resolve host:port → SocketAddr (handles both IP and hostname)
        let socket_addr = addr_str
            .to_socket_addrs()
            .ok()
            .and_then(|mut addrs| addrs.next());

        let Some(addr) = socket_addr else {
            self.state = RpcState::Error(format!(
                "Cannot resolve {}:{}",
                self.config.host, self.config.port
            ));
            return;
        };

        match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(stream) => {
                // Set non-blocking with short read timeout for poll()-based reading
                stream.set_nonblocking(true).ok();
                stream
                    .set_read_timeout(Some(Duration::from_millis(10)))
                    .ok();
                stream.set_write_timeout(Some(Duration::from_secs(2))).ok();

                self.stream = Some(stream);
                self.state = RpcState::Connected;
                self.read_buf.clear();
                self.init_sent = false;
                eprintln!(
                    "[pi-rpc @{}ms] Connected to PI relay at {}",
                    self.elapsed_ms(),
                    addr
                );
            }
            Err(e) => {
                eprintln!("[pi-rpc] Connection failed: {}", e);
                self.state = RpcState::Error(format!("Connection failed: {}", e));
            }
        }
    }

    // ── JSONL Processing ──

    fn process_lines(&mut self) {
        loop {
            // Find LF delimiter
            let Some(nl_pos) = self.read_buf.iter().position(|&b| b == b'\n') else {
                break;
            };

            // Extract line (strip trailing \r if present)
            let mut line: Vec<u8> = self.read_buf.drain(..=nl_pos).collect();
            if line.last() == Some(&b'\r') {
                line.pop();
            }

            let line_str = match String::from_utf8(line) {
                Ok(s) => s,
                Err(_) => continue, // Skip invalid UTF-8
            };

            let trimmed = line_str.trim();
            if trimmed.is_empty() {
                continue;
            }

            self.handle_event(trimmed);
        }
    }

    fn handle_event(&mut self, json: &str) {
        let event_type = json_str_field(json, "type");
        // Log all events for debugging
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/pilink_debug.log")
            .and_then(|mut f| {
                writeln!(
                    f,
                    "[pi-rpc @{}ms] ← event: type={:?} json_len={}",
                    self.elapsed_ms(),
                    event_type,
                    json.len()
                )
            });

        match event_type.as_deref() {
            Some("init_sessions") => self.handle_init_sessions(json),
            Some("message_update") => self.handle_message_update(json),
            Some("agent_settled") => self.handle_agent_settled(),
            Some("agent_end") => self.handle_agent_end(json),
            Some("tool_execution_end") => self.handle_tool_end(json),
            Some("compaction_start") => {
                if let Some(ref mut s) = self.current_session {
                    s.messages.push(Message {
                        role: MessageRole::System,
                        content: "⟳ Compacting context…".into(),
                    });
                }
            }
            Some("compaction_end") => {
                // Remove the compaction message and continue
                if let Some(ref mut s) = self.current_session {
                    if let Some(last) = s.messages.last() {
                        if last.content.contains("Compacting") {
                            s.messages.pop();
                        }
                    }
                }
            }
            Some("auto_retry_start") => {
                // Only add "Retrying" if there isn't already one at the end
                // (PI can retry multiple times, don't accumulate messages).
                if let Some(ref mut s) = self.current_session {
                    let already_retrying = s
                        .messages
                        .last()
                        .map(|m| m.content.contains("Retrying"))
                        .unwrap_or(false);
                    if !already_retrying {
                        s.messages.push(Message {
                            role: MessageRole::System,
                            content: "⟳ Retrying (transient error)…".into(),
                        });
                    }
                }
            }
            Some("auto_retry_end") => {
                // Remove retry notice (if present at end)
                if let Some(ref mut s) = self.current_session {
                    if let Some(last) = s.messages.last() {
                        if last.content.contains("Retrying") {
                            s.messages.pop();
                        }
                    }
                }
            }
            Some("extension_ui_request") => self.handle_extension_ui(json),
            Some("response") => self.handle_response(json),
            Some("error") => {
                // PI error event — log and show in session
                let msg = json_str_field(json, "message")
                    .or_else(|| json_str_field(json, "error"))
                    .unwrap_or_else(|| "Unknown error".to_string());
                eprintln!("[pi-rpc @{}ms] ← error event: {}", self.elapsed_ms(), msg);
                if let Some(ref mut s) = self.current_session {
                    s.messages.push(Message {
                        role: MessageRole::System,
                        content: format!("⚠ Error: {}", msg),
                    });
                    s.status = SessionStatus::Done;
                }
            }
            _ => {
                // Log unknown event types for debugging
                if let Some(ref et) = event_type {
                    eprintln!(
                        "[pi-rpc @{}ms] ← unhandled event type: {}",
                        self.elapsed_ms(),
                        et
                    );
                }
            }
        }
    }

    fn handle_message_update(&mut self, json: &str) {
        // Extract assistantMessageEvent.type and delta
        let amt_type = json_nested_str(json, "assistantMessageEvent", "type");
        let delta = json_nested_str(json, "assistantMessageEvent", "delta");

        match amt_type.as_deref() {
            Some("thinking_start") => {
                // Thinking block begins — flush any pending text as a separate
                // assistant message so text and thinking don't merge into one blob.
                if self.streaming_active && !self.streaming_text.is_empty() {
                    self.finalize_streaming();
                }
                self.streaming_text.clear();
                self.streaming_active = true;
                self.display_state = DisplayState::Thinking;
                // Remove the empty assistant placeholder if it was never filled.
                // (start_session / send_message push an empty Assistant that stays
                // empty when thinking arrives before any text.)
                if let Some(ref mut session) = self.current_session {
                    if let Some(idx) = self.assistant_msg_idx {
                        if let Some(msg) = session.messages.get(idx) {
                            if msg.role == MessageRole::Assistant && msg.content.is_empty() {
                                session.messages.remove(idx);
                            }
                        }
                    }
                    session.messages.push(Message {
                        role: MessageRole::Thinking,
                        content: String::new(),
                    });
                    self.assistant_msg_idx = Some(session.messages.len() - 1);
                }
            }
            Some("thinking_delta") => {
                if let Some(d) = delta {
                    self.streaming_text.push_str(&d);
                    self.update_assistant_message();
                }
            }
            Some("thinking_end") => {
                if let Some(d) = delta {
                    self.streaming_text.push_str(&d);
                }
                self.streaming_active = false;
                self.update_assistant_message();
            }
            Some("text_start") => {
                // If the previous thinking block wasn't finalized, flush it now.
                if self.streaming_active && !self.streaming_text.is_empty() {
                    self.finalize_streaming();
                }
                self.streaming_text.clear();
                self.streaming_active = true;
                self.display_state = DisplayState::AssistantText;
                // Push a new Assistant placeholder message for the text block.
                if let Some(ref mut session) = self.current_session {
                    session.messages.push(Message {
                        role: MessageRole::Assistant,
                        content: String::new(),
                    });
                    self.assistant_msg_idx = Some(session.messages.len() - 1);
                }
            }
            Some("text_delta") => {
                if let Some(d) = delta {
                    self.streaming_text.push_str(&d);
                    self.update_assistant_message();
                }
            }
            Some("text_end") => {
                if let Some(d) = delta {
                    self.streaming_text.push_str(&d);
                }
                self.streaming_active = false;
                self.update_assistant_message();
            }
            Some("done") => {
                self.finalize_streaming();
            }
            Some("toolcall_start") => {
                // Flush any pending streaming text so the tool marker stays separate.
                if self.streaming_active && !self.streaming_text.is_empty() {
                    self.finalize_streaming();
                }
                let tool_name = json_nested_str(json, "assistantMessageEvent", "name")
                    .or_else(|| json_nested_str(json, "toolCall", "name"));
                // Update display state based on tool name.
                // Consecutive calls of the same tool keep the same state;
                // a different tool changes the image.
                if let Some(name) = tool_name {
                    self.display_state = match name.as_str() {
                        "read" => DisplayState::ToolRead,
                        "bash" => DisplayState::ToolBash,
                        _ => DisplayState::ToolOther,
                    };
                    if let Some(ref mut s) = self.current_session {
                        s.messages.push(Message {
                            role: MessageRole::System,
                            content: format!("⚙ {}", name),
                        });
                    }
                }
            }
            Some("toolcall_end") => {
                // Close the arguments paren that may have been opened by toolcall_delta.
                if let Some(ref mut s) = self.current_session {
                    if let Some(last) = s.messages.last_mut() {
                        if last.role == MessageRole::System
                            && last.content.starts_with("⚙")
                            && last.content.contains('(')
                            && !last.content.ends_with(')')
                        {
                            last.content.push(')');
                        }
                    }
                }
                self.streaming_active = false;
            }
            Some("toolcall_delta") => {
                // Tool-call argument streaming — append argument snippet to the
                // last System message that was pushed by the preceding
                // toolcall_start event.  Truncate long arguments.
                if let Some(d) = delta {
                    if let Some(ref mut s) = self.current_session {
                        if let Some(last) = s.messages.last_mut() {
                            if last.role == MessageRole::System && last.content.starts_with("⚙") {
                                let snippet = truncate_at_char_boundary(&d, 80);
                                if !last.content.contains("(") {
                                    last.content.push_str(" (");
                                }
                                last.content.push_str(snippet);
                            }
                        }
                    }
                }
            }
            _ => {}
        }

        // Extract token usage from the partial message if available
        self.try_update_usage(json);
    }

    fn handle_agent_settled(&mut self) {
        self.finalize_streaming();
        self.display_state = DisplayState::Done;
        if let Some(ref mut session) = self.current_session {
            session.status = SessionStatus::Done;
        }
        // The agent has reached its final decision — victory feedback.
        if !self.is_view_mode() && !self.is_loading_history() {
            crate::sounds::play_victory();
        }
        // Refresh cumulative token/cost after each turn completes.
        self.send_raw(r#"{"id":"stats-refresh","type":"get_session_stats"}"#);
        // Ask relay for a fresh session list so the Dashboard shows any
        // newly-created session files without needing a full reconnect.
        self.refresh_session_history();
    }

    fn handle_agent_end(&mut self, json: &str) {
        // Check willRetry — if true, don't finalize yet
        let will_retry = json_bool_field(json, "willRetry");
        if !will_retry {
            self.finalize_streaming();
            self.display_state = DisplayState::Done;
            if let Some(ref mut session) = self.current_session {
                session.status = SessionStatus::Done;
            }
            // Refresh cumulative token/cost after run ends.
            self.send_raw(r#"{"id":"stats-end","type":"get_session_stats"}"#);
        }
    }

    /// Resolve a status check: compare the daemon's REAL isStreaming with our
    /// local SessionStatus, sync the latter (it may be stale after reconnects
    /// or missed agent_settled events), and hand the decision to the app via
    /// status_check_result.
    fn handle_status_check_response(&mut self, json: &str) {
        let Some(text) = self.pending_status_check_prompt.take() else {
            // Late response after a timeout fallback — ignore.
            return;
        };
        let streaming = json_extract_object(json, "data")
            .map(|d| json_bool_field(&d, "isStreaming"))
            .unwrap_or(false);
        let local_working = self
            .current_session
            .as_ref()
            .map(|s| s.status == SessionStatus::Working)
            .unwrap_or(false);
        eprintln!(
            "[pi-rpc @{}ms] status-check: daemon isStreaming={}, local Working={} (prompt {} chars)",
            self.elapsed_ms(),
            streaming,
            local_working,
            text.len()
        );
        if streaming && !local_working {
            // Daemon is working but we thought it was idle — sync so the UI
            // keeps showing the spinner after the menu/dialog path.
            if let Some(ref mut s) = self.current_session {
                s.status = SessionStatus::Working;
                self.display_state = DisplayState::Thinking;
            }
        } else if !streaming && local_working {
            // Local status was stale — sync so send_message_smart routes as
            // a direct prompt instead of a queued follow_up.
            if let Some(ref mut s) = self.current_session {
                s.status = SessionStatus::Done;
            }
            self.finalize_streaming();
            self.display_state = DisplayState::Done;
        }
        self.status_check_result = Some((text, streaming));
    }

    /// Handle command responses (get_state, get_available_models, etc.)
    fn handle_response(&mut self, json: &str) {
        let command = json_str_field(json, "command");
        let id = json_str_field(json, "id");
        // Log all responses for debugging
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/pilink_debug.log")
            .and_then(|mut f| {
                writeln!(
                    f,
                    "[pi-rpc @{}ms] handle_response: command={:?} id={:?} json_len={}",
                    self.elapsed_ms(),
                    command,
                    id,
                    json.len()
                )
            });

        match command.as_deref() {
            Some("get_state") if id.as_deref() == Some("status-check") => {
                self.handle_status_check_response(json);
            }
            Some("get_state") => {
                // Extract model info and update current model.
                // Only update model from init-state (handshake), not from model-refresh
                // (which comes after set_model and may return stale data).
                let is_init = id.as_deref() == Some("init-state");
                eprintln!(
                    "[pi-rpc @{}ms] get_state response: id={:?}, is_init={}",
                    self.elapsed_ms(),
                    id,
                    is_init
                );
                if let Some(data) = json_extract_object(json, "data") {
                    if let Some(model_obj) = json_extract_object(&data, "model") {
                        let provider = json_str_field(&model_obj, "provider")
                            .unwrap_or_else(|| "".to_string());
                        let model_id =
                            json_str_field(&model_obj, "id").unwrap_or_else(|| "".to_string());
                        eprintln!(
                            "[pi-rpc @{}ms] model_obj: provider='{}', id='{}'",
                            self.elapsed_ms(),
                            provider,
                            model_id
                        );
                        // Only update model from init-state handshake
                        if is_init && !provider.is_empty() && !model_id.is_empty() {
                            self.current_model = Some(Model::new(&provider, &model_id));
                            self.models_handshake_done = true;
                            eprintln!(
                                "[pi-rpc @{}ms] ✓ Updated current_model to {}/{}",
                                self.elapsed_ms(),
                                provider,
                                model_id
                            );
                        }

                        // Always update context window
                        if let Some(cw) = json_num_field(&model_obj, "contextWindow") {
                            self.token_usage.limit = cw;
                        }
                    }
                    // Parse thinking level from get_state response
                    if let Some(tl) = json_str_field(&data, "thinkingLevel") {
                        self.thinking_level = ThinkingLevel::from_rpc(&tl);
                        eprintln!(
                            "[pi-rpc @{}ms] thinking level: {}",
                            self.elapsed_ms(),
                            self.thinking_level.label()
                        );
                    }
                }
                eprintln!(
                    "[pi-rpc @{}ms] Current model: {}",
                    self.elapsed_ms(),
                    self.current_model
                        .as_ref()
                        .map(|m| m.display_name())
                        .unwrap_or_else(|| "(none)".into())
                );
            }
            Some("cycle_thinking_level") => {
                // PI returns the new level: {"data":{"level":"high"}}
                if let Some(data) = json_extract_object(json, "data") {
                    if let Some(level_str) = json_str_field(&data, "level") {
                        self.thinking_level = ThinkingLevel::from_rpc(&level_str);
                        eprintln!(
                            "[pi-rpc @{}ms] cycle_thinking_level → {}",
                            self.elapsed_ms(),
                            self.thinking_level.label()
                        );
                    }
                }
            }
            Some("get_available_models") => {
                // Parse array of model objects
                if let Some(data) = json_extract_object(json, "data") {
                    if let Some(models_json) = json_extract_array_raw(&data, "models") {
                        let mut new_models: Vec<Model> = Vec::new();
                        for model_json in split_json_array(&models_json) {
                            let provider = json_str_field(&model_json, "provider");
                            let model_id = json_str_field(&model_json, "id");
                            if let (Some(p), Some(m)) = (provider, model_id) {
                                new_models.push(Model::new(&p, &m));
                            }
                        }
                        if !new_models.is_empty() {
                            self.available_models = new_models;
                            self.models_handshake_done = true;
                            eprintln!(
                                "[pi-rpc @{}ms] {} models available",
                                self.elapsed_ms(),
                                self.available_models.len()
                            );
                        } else {
                            eprintln!("[pi-rpc @{}ms] get_available_models returned empty array, keeping defaults", self.elapsed_ms());
                        }
                    }
                } else {
                    eprintln!(
                        "[pi-rpc @{}ms] get_available_models: no data field in response",
                        self.elapsed_ms()
                    );
                }
            }
            Some("get_session_stats") => {
                // PI returns cumulative tokens/cost for the session.
                // We only update cost from here — token_usage.used should reflect
                // the LAST step's context size (set by try_update_usage during
                // streaming, or by set_displayed_cost from the relay's last_tokens
                // for historical sessions), NOT the cumulative total.
                if let Some(data) = json_extract_object(json, "data") {
                    let cost = json_num_field_as_f64(&data, "cost");
                    if let Some(c) = cost {
                        if c > 0.0 {
                            self.token_usage.cost_usd = c;
                        }
                    }
                }
                eprintln!(
                    "[pi-rpc @{}ms] session_stats: used={}, cost={:.4}",
                    self.elapsed_ms(),
                    self.token_usage.used,
                    self.token_usage.cost_usd
                );
            }
            Some("switch_session") => {
                // PI switched to a historical session — now request messages + stats.
                let cancelled = json_extract_object(json, "data")
                    .map(|d| json_bool_field(&d, "cancelled"))
                    .unwrap_or(false);
                let skip_get_messages = self.skip_get_messages_after_switch;
                self.skip_get_messages_after_switch = false;
                if !cancelled {
                    if skip_get_messages {
                        // switch_session_live() — follow-up mode, skip get_messages
                        // (user already sees the session, just wants to send a prompt).
                        self.send_raw(r#"{"id":"ss-stats","type":"get_session_stats"}"#);
                        self.loading_history = false;
                        eprintln!("[pi-rpc @{}ms] switch_session OK (live/follow-up) — skipped get_messages, requested get_session_stats only", self.elapsed_ms());
                    } else {
                        self.send_raw(r#"{"id":"ss-msgs","type":"get_messages"}"#);
                        self.send_raw(r#"{"id":"ss-stats","type":"get_session_stats"}"#);
                        eprintln!("[pi-rpc @{}ms] switch_session OK — requested get_messages + get_session_stats", self.elapsed_ms());
                    }
                } else {
                    eprintln!(
                        "[pi-rpc @{}ms] switch_session cancelled by extension",
                        self.elapsed_ms()
                    );
                    self.loading_history = false;
                    self.pending_session_load = None;
                }
            }
            Some("new_session") => {
                // PI created a new session file — now send the stashed prompt.
                // `start_session` sends `new_session` first, then waits for
                // this response before dispatching the actual `prompt`.
                let cancelled = json_extract_object(json, "data")
                    .map(|d| json_bool_field(&d, "cancelled"))
                    .unwrap_or(false);
                if !cancelled {
                    if let Some(prompt) = self.pending_new_session_prompt.take() {
                        let escaped = json_escape(&prompt);
                        let cmd = format!(
                            r#"{{"id":"req-{}","type":"prompt","message":"{}"}}"#,
                            self.next_req_id(),
                            escaped
                        );
                        eprintln!(
                            "[pi-rpc @{}ms] new_session OK — sending prompt ({} chars)",
                            self.elapsed_ms(),
                            prompt.len()
                        );
                        self.send_raw(&cmd);
                    } else {
                        eprintln!(
                            "[pi-rpc @{}ms] new_session OK — no pending prompt",
                            self.elapsed_ms()
                        );
                    }
                } else {
                    eprintln!(
                        "[pi-rpc @{}ms] new_session cancelled by extension — prompt dropped",
                        self.elapsed_ms()
                    );
                    self.pending_new_session_prompt = None;
                    // Mark the local session as done with an error message
                    if let Some(ref mut session) = self.current_session {
                        session.status = SessionStatus::Done;
                        session.messages.push(Message {
                            role: MessageRole::System,
                            content: "New session cancelled by extension.".into(),
                        });
                    }
                    self.display_state = DisplayState::Done;
                }
            }
            Some("set_model") => {
                // PI confirmed model change — update current model from response.
                // The response contains the full Model object in data.
                if let Some(data) = json_extract_object(json, "data") {
                    let provider =
                        json_str_field(&data, "provider").unwrap_or_else(|| "".to_string());
                    let model_id = json_str_field(&data, "id").unwrap_or_else(|| "".to_string());
                    if !provider.is_empty() && !model_id.is_empty() {
                        self.current_model = Some(Model::new(&provider, &model_id));
                        eprintln!(
                            "[pi-rpc @{}ms] set_model confirmed: {}",
                            self.elapsed_ms(),
                            self.current_model
                                .as_ref()
                                .map(|m| m.display_name())
                                .unwrap_or_else(|| "(none)".into())
                        );
                    }
                    // Also update context window if present
                    if let Some(cw) = json_num_field(&data, "contextWindow") {
                        self.token_usage.limit = cw;
                    }
                }
                // Also parse thinking level if present
                if let Some(data) = json_extract_object(json, "data") {
                    if let Some(tl) = json_str_field(&data, "thinkingLevel") {
                        self.thinking_level = ThinkingLevel::from_rpc(&tl);
                    }
                }
            }
            _ => {
                // Other responses (prompt ack) — log but ignore
                if let Some(ref cmd) = command {
                    eprintln!(
                        "[pi-rpc @{}ms] response: {} (id: {:?})",
                        self.elapsed_ms(),
                        cmd,
                        id
                    );
                }
            }
        }

        // Handle get_messages response — populate session history
        // This handles both PI's get_messages and relay's session_messages.
        // Clear the load markers unconditionally (even on malformed responses)
        // so a bad reply can't trigger endless resends on every reconnect.
        let _ = std::fs::OpenOptions::new()
            .create(true).append(true).open("/tmp/pilink_debug.log")
            .and_then(|mut f| writeln!(f, "[pi-rpc @{}ms] checking get_messages: command={:?} loading_history={} pending_load={:?}",
                self.elapsed_ms(), command, self.loading_history, self.pending_session_load));
        if command.as_deref() == Some("get_messages") && self.loading_history {
            eprintln!("[pi-rpc @{}ms] ← get_messages response received (json_len={}, loading_history→false, pending_load={:?})",
                      self.elapsed_ms(), json.len(), self.pending_session_load);
            // Also log to file for Anbernic debugging
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("/tmp/pilink_debug.log")
                .and_then(|mut f| {
                    writeln!(
                        f,
                        "[pi-rpc @{}ms] ← get_messages response: json_len={} pending_load={:?}",
                        self.elapsed_ms(),
                        json.len(),
                        self.pending_session_load
                    )
                });
            self.handle_get_messages_response(json);
            self.loading_history = false;
            // In view mode, keep pending_session_load so we know which file
            // to switch to if the user sends a prompt later.
            if !self.view_mode {
                self.pending_session_load = None;
            }
            eprintln!("[pi-rpc @{}ms] get_messages done: loading_history=false, pending_load={:?}, view_mode={}",
                      self.elapsed_ms(), self.pending_session_load, self.view_mode);
        } else if command.as_deref() == Some("get_messages") && !self.loading_history {
            eprintln!("[pi-rpc @{}ms] ← get_messages response received BUT loading_history=false — ignoring (stale response?) pending_load={:?}",
                      self.elapsed_ms(), self.pending_session_load);
            let _ = std::fs::OpenOptions::new()
                .create(true).append(true).open("/tmp/pilink_debug.log")
                .and_then(|mut f| writeln!(f, "[pi-rpc @{}ms] ← get_messages STALE: loading_history=false pending_load={:?}",
                    self.elapsed_ms(), self.pending_session_load));
        }
    }

    /// Parse get_messages response and populate current_session.messages.
    /// Format: {"type":"response","command":"get_messages","data":{"messages":[...]}}
    fn handle_get_messages_response(&mut self, json: &str) {
        eprintln!(
            "[pi-rpc @{}ms] handle_get_messages_response: parsing json_len={}",
            self.elapsed_ms(),
            json.len()
        );
        // Also log to file for Anbernic debugging
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("/tmp/pilink_debug.log")
            .and_then(|mut f| {
                writeln!(
                    f,
                    "[pi-rpc @{}ms] handle_get_messages_response: json_len={}",
                    self.elapsed_ms(),
                    json.len()
                )
            });
        let data = match json_extract_object(json, "data") {
            Some(d) => d,
            None => {
                eprintln!("[pi-rpc @{}ms] get_messages: no data field — session will stay on 'Loading session…'",
                          self.elapsed_ms());
                return;
            }
        };
        // Check for error field in data (relay read failure)
        if let Some(err) = json_str_field(&data, "error") {
            eprintln!(
                "[pi-rpc @{}ms] get_messages: relay returned error: '{}'",
                self.elapsed_ms(),
                err
            );
        }
        let messages_arr = match json_extract_array_raw(&data, "messages") {
            Some(a) => a,
            None => {
                eprintln!("[pi-rpc @{}ms] get_messages: no messages array — session will stay on 'Loading session…'",
                          self.elapsed_ms());
                return;
            }
        };

        let mut parsed: Vec<Message> = Vec::new();
        for msg_json in split_json_array(&messages_arr) {
            // PI wraps messages in {type:"message", message:{role,content,...}}.
            // Relay returns {role,content} directly.  Unwrap PI format if present.
            let inner = if json_str_field(&msg_json, "type").as_deref() == Some("message") {
                json_extract_object(&msg_json, "message").unwrap_or(msg_json.clone())
            } else {
                msg_json.clone()
            };
            let role_str = json_str_field(&inner, "role").unwrap_or_default();

            match role_str.as_str() {
                "assistant" => {
                    // Split assistant content blocks (text, thinking, toolCall)
                    // into separate messages so the renderer can style each type.
                    let blocks = extract_content_blocks(&inner);
                    if blocks.is_empty() {
                        // Fallback: plain-text extraction for legacy sessions.
                        let text = extract_message_text(&inner);
                        if !text.is_empty() {
                            parsed.push(Message {
                                role: MessageRole::Assistant,
                                content: text,
                            });
                        }
                    }
                    for block in blocks {
                        if !block.content.is_empty() {
                            parsed.push(block);
                        }
                    }
                }
                "toolResult" => {
                    let tool_name = json_str_field(&inner, "toolName").unwrap_or_default();
                    // Skip the output of `read` calls — the call header (⚙ read path)
                    // already shows what was read, the file body is just noise.
                    if tool_name == "read" {
                        continue;
                    }
                    let text = extract_message_text(&inner);
                    if !text.is_empty() {
                        // Prefix with tool name so the user can see which tool produced this output.
                        let content = if tool_name.is_empty() {
                            text
                        } else {
                            format!("[{}] {}", tool_name, text)
                        };
                        parsed.push(Message {
                            role: MessageRole::ToolResult,
                            content,
                        });
                    }
                }
                "user" => {
                    let text = extract_message_text(&inner);
                    if !text.is_empty() {
                        parsed.push(Message {
                            role: MessageRole::User,
                            content: text,
                        });
                    }
                }
                _ => {
                    // system / unknown roles
                    let text = extract_message_text(&inner);
                    if !text.is_empty() {
                        parsed.push(Message {
                            role: MessageRole::System,
                            content: text,
                        });
                    }
                }
            }
        }

        // Also try to get the session name/title from the first message or session metadata
        let title = json_str_field(&data, "sessionName").unwrap_or_else(|| {
            // Use the first user message as title
            parsed
                .iter()
                .find(|m| m.role == MessageRole::User)
                .map(|m| m.content.chars().take(60).collect())
                .unwrap_or_else(|| "Session".to_string())
        });

        eprintln!(
            "[pi-rpc @{}ms] get_messages: parsed {} messages, title='{}', current_session={}",
            self.elapsed_ms(),
            parsed.len(),
            title,
            if self.current_session.is_some() {
                "Some"
            } else {
                "None"
            }
        );

        if parsed.is_empty() {
            eprintln!(
                "[pi-rpc @{}ms] ⚠ get_messages: ZERO messages parsed — session will appear empty",
                self.elapsed_ms()
            );
        }

        if let Some(ref mut session) = self.current_session {
            // Historical sessions are always complete
            self.display_state = DisplayState::Done;
            session.messages = parsed;
            session.title = title;
            session.status = SessionStatus::Done;
            session.scroll_position = 0;
        } else {
            eprintln!("[pi-rpc @{}ms] ⚠ get_messages: current_session is None — parsed messages discarded!",
                      self.elapsed_ms());
        }

        // If the user sent a prompt while switch_session + get_messages was
        // in flight, dispatch it now that the session is fully loaded and
        // idle (status=Done).  send_prompt adds a user message + empty
        // assistant placeholder locally and sends the `prompt` RPC command.
        if let Some(pending) = self.pending_prompt.take() {
            eprintln!(
                "[pi-rpc @{}ms] dispatching pending_prompt ({} chars) after get_messages",
                self.elapsed_ms(),
                pending.len()
            );
            self.send_prompt(&pending);
        }
    }

    fn handle_init_sessions(&mut self, json: &str) {
        // Relay sends: {"type":"init_sessions","entries":[{"id":"...","name":"...","timestamp":"...","file":"..."}]}
        self.history.clear();
        // Single string-aware pass: track JSON string literals (with \" escapes)
        // and only react to structural brackets outside strings. The old parser
        // matched brackets by depth WITHOUT string awareness, so a session
        // preview containing an unbalanced '[' or ']' (e.g. truncated code like
        // "ffmpeg [in" inside preview text) made the entries array appear to
        // never close — 0 sessions parsed (bug: VideoStitcher showed no history).
        let mut in_str = false;
        let mut escaped = false;
        let mut arr_depth = 0usize; // inside the entries array
        let mut obj_depth = 0usize; // inside the current entry object
        let mut obj_start: Option<usize> = None;
        for (i, c) in json.char_indices() {
            if in_str {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_str = false;
                }
                continue;
            }
            match c {
                '"' => in_str = true,
                '[' => arr_depth += 1,
                ']' => arr_depth = arr_depth.saturating_sub(1),
                '{' if arr_depth > 0 => {
                    if obj_depth == 0 {
                        obj_start = Some(i);
                    }
                    obj_depth += 1;
                }
                '}' if arr_depth > 0 => {
                    obj_depth = obj_depth.saturating_sub(1);
                    if obj_depth == 0 {
                        if let Some(start) = obj_start.take() {
                            let obj_str = &json[start..=i];
                            let id = json_str_field(obj_str, "id").unwrap_or_default();
                            let name = json_str_field(obj_str, "name").unwrap_or_default();
                            let preview = json_str_field(obj_str, "preview").unwrap_or_default();
                            let timestamp =
                                json_str_field(obj_str, "timestamp").unwrap_or_default();
                            let file = json_str_field(obj_str, "file").unwrap_or_default();
                            let total_cost =
                                json_num_field_as_f64(obj_str, "total_cost").unwrap_or(0.0);
                            let last_tokens =
                                json_num_field(obj_str, "last_tokens").unwrap_or(0) as u64;
                            self.history.push(SessionEntry {
                                id,
                                name,
                                preview,
                                timestamp,
                                file,
                                total_cost,
                                last_tokens,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        eprintln!(
            "[pi-rpc @{}ms] Received {} session history entries",
            self.elapsed_ms(),
            self.history.len()
        );
    }

    fn handle_tool_end(&mut self, json: &str) {
        let is_error = json_bool_field(json, "isError");
        let result_text = json_nested_str(json, "result", "text")
            .or_else(|| json_nested_str(json, "result", "content"));

        if is_error {
            if let Some(ref mut s) = self.current_session {
                let err = result_text.unwrap_or_else(|| "unknown error".into());
                s.messages.push(Message {
                    role: MessageRole::System,
                    content: format!("⚠ Tool error: {}", &err[..err.len().min(200)]),
                });
            }
        }
        // Successful tool results are handled by the LLM in its next turn.
    }

    fn handle_extension_ui(&mut self, json: &str) {
        let Some(method) = json_str_field(json, "method") else {
            return;
        };

        match method.as_str() {
            // ── Dialog methods — block until the client sends extension_ui_response ──
            "select" | "confirm" | "input" | "editor" => {
                let id = json_str_field(json, "id").unwrap_or_default();
                if id.is_empty() {
                    eprintln!(
                        "[pi-rpc @{}ms] extension_ui_request {} without id — ignored",
                        self.elapsed_ms(),
                        method
                    );
                    return;
                }
                let title = json_str_field(json, "title").unwrap_or_else(|| "PI asks".into());
                let options = if method == "select" {
                    json_str_array_from(json, "options")
                } else {
                    Vec::new()
                };
                let message = if method == "confirm" {
                    json_str_field(json, "message")
                } else {
                    None
                };
                let placeholder = if method == "input" {
                    json_str_field(json, "placeholder")
                } else {
                    None
                };
                let prefill = if method == "editor" {
                    json_str_field(json, "prefill")
                } else {
                    None
                };
                let dialog_method = match method.as_str() {
                    "select" => DialogMethod::Select,
                    "confirm" => DialogMethod::Confirm,
                    "input" => DialogMethod::Input,
                    _ => DialogMethod::Editor,
                };

                eprintln!(
                    "[pi-rpc @{}ms] ← extension_ui_request {} id={} title={:?}",
                    self.elapsed_ms(),
                    method,
                    id,
                    title
                );

                // Keep the question in the transcript + mark the session as
                // waiting for the user, then hand the dialog to the app
                // (AnswerSelector fullscreen mode).
                if let Some(ref mut s) = self.current_session {
                    s.status = SessionStatus::WaitingUserInput;
                    let q = match &message {
                        Some(m) => format!("{}\n{}", title, m),
                        None => title.clone(),
                    };
                    s.messages.push(Message {
                        role: MessageRole::System,
                        content: format!("❓ {}", q),
                    });
                }
                self.display_state = DisplayState::WaitingInput;
                self.pending_dialog = Some(PendingDialog {
                    id,
                    method: dialog_method,
                    title,
                    message,
                    options,
                    placeholder,
                    prefill,
                });
            }
            // ── Fire-and-forget (notify/setStatus/setWidget/setTitle/…) — nothing to answer ──
            _ => {
                eprintln!(
                    "[pi-rpc @{}ms] ← extension_ui_request (fire-and-forget) method={}",
                    self.elapsed_ms(),
                    method
                );
            }
        }
    }

    // ── Helpers ──

    fn finalize_streaming(&mut self) {
        self.streaming_active = false;
        self.streaming_text.clear();
        self.assistant_msg_idx = None;
    }

    fn update_assistant_message(&mut self) {
        if let (Some(idx), Some(ref mut session)) =
            (self.assistant_msg_idx, &mut self.current_session)
        {
            if let Some(msg) = session.messages.get_mut(idx) {
                msg.content = self.streaming_text.clone();
            }
        }
    }

    fn try_update_usage(&mut self, json: &str) {
        // Usage is in message.usage (not top-level)
        if let Some(msg) = json_extract_object(json, "message") {
            if let Some(usage_block) = json_extract_object(&msg, "usage") {
                let input = json_num_field(&usage_block, "input").unwrap_or(0);
                let cache_read = json_num_field(&usage_block, "cacheRead").unwrap_or(0);
                let cache_write = json_num_field(&usage_block, "cacheWrite").unwrap_or(0);

                // Context size = input tokens (including cache), NOT output.
                // This represents how much of the context window is used.
                let context_size = input + cache_read + cache_write;
                if context_size > 0 {
                    self.token_usage.used = context_size;
                }

                // Extract cost if present
                if let Some(cost_block) = json_extract_object(&usage_block, "cost") {
                    let total_cost = json_num_field_as_f64(&cost_block, "total").unwrap_or(0.0);
                    if total_cost > 0.0 {
                        self.token_usage.cost_usd = total_cost;
                    }
                }
            }

            // Extract contextWindow from message if present
            if let Some(cw) = json_num_field(&msg, "contextWindow") {
                self.token_usage.limit = cw;
            }
        }
    }

    fn send_raw(&mut self, json: &str) {
        if let Some(ref mut stream) = self.stream {
            let mut data = json.as_bytes().to_vec();
            data.push(b'\n');
            if let Err(e) = stream.write_all(&data) {
                eprintln!(
                    "[pi-rpc @{}ms] Write error: {} (loading_history={})",
                    self.elapsed_ms(),
                    e,
                    self.loading_history
                );
                self.state = RpcState::Error(format!("Write error: {}", e));
                // The session_messages request we just tried to send is gone;
                // let the reconnect path resend the pending load.
                self.loading_history = false;
            }
        } else {
            // Stream is None — command silently dropped
            if self.loading_history {
                eprintln!("[pi-rpc @{}ms] send_raw: stream is None, dropping command while loading_history=true!",
                          self.elapsed_ms());
                let _ = std::fs::OpenOptions::new()
                    .create(true).append(true).open("/tmp/pilink_debug.log")
                    .and_then(|mut f| writeln!(f, "[pi-rpc @{}ms] send_raw: STREAM IS NONE, dropping command! loading_history=true", self.elapsed_ms()));
            }
        }
    }

    fn next_req_id(&mut self) -> u32 {
        let id = self.next_req_id;
        self.next_req_id += 1;
        id
    }
}

// ── Message text extraction (handles string or array-of-blocks content) ──

/// Extract text from a message object. content can be a plain string (user)
/// or an array of content blocks (assistant / toolResult).
///
/// Truncate `s` to at most `max_bytes`, ending on a UTF-8 char boundary.
///
/// Direct byte slicing (`&s[..N]`) panics when `N` falls inside a multibyte
/// character (Cyrillic, CJK, emoji).  This walks back to the nearest char
/// boundary so callers never panic on user/tool content.
pub fn truncate_at_char_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut i = max_bytes;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    &s[..i]
}

/// Assistant blocks: {"type":"text","text":"..."}, {"type":"thinking",...}, {"type":"toolCall",...}
/// toolResult blocks: {"type":"text","text":"..."}
///
/// Returns the concatenated text. Tool calls are rendered as "[tool:name]" markers.
fn extract_message_text(msg_json: &str) -> String {
    // 1. Try plain-string content first (user messages usually have this)
    if let Some(text) = json_str_field(msg_json, "content") {
        if !text.is_empty() {
            return text;
        }
    }

    // 2. Try array content (assistant / toolResult)
    // Find the start of the "content":[...] value
    let val_start = match find_field_value(msg_json, "content") {
        Some(v) => v,
        None => return String::new(),
    };
    if !val_start.starts_with('[') {
        return String::new(); // not an array — nothing more to parse
    }

    // Walk the array contents: find each {...} block object
    let mut result = String::new();
    walk_json_array_bodies(val_start, |block| {
        let block_type = json_str_field(block, "type").unwrap_or_default();
        match block_type.as_str() {
            "text" => {
                if let Some(text) = json_str_field(block, "text") {
                    if !result.is_empty() {
                        result.push('\n');
                    }
                    result.push_str(&text);
                }
            }
            "thinking" => {
                if let Some(text) = json_str_field(block, "thinking") {
                    if !result.is_empty() {
                        result.push('\n');
                    }
                    result.push_str("💭 ");
                    result.push_str(&text);
                }
            }
            "toolCall" => {
                let tool_name = json_str_field(block, "name").unwrap_or_else(|| "tool".into());
                if !result.is_empty() {
                    result.push('\n');
                }
                result.push('[');
                result.push_str(&tool_name);
                result.push(']');
            }
            _ => {}
        }
    });

    result
}

/// Extract the content array of an assistant message as individual typed Messages.
///
/// Returns a Vec where each element is one content block from the assistant:
///   - {"type":"text","text":"..."}       --> Message { role: Assistant, content }
///   - {"type":"thinking","thinking":"..."} --> Message { role: Thinking, content }
///   - {"type":"toolCall",...}            --> Message { role: System, content: "[toolName]" }
///
/// Returns an empty Vec if the content is not an array (plain string) or has no
/// blocks -- the caller then falls back to extract_message_text.
fn extract_content_blocks(msg_json: &str) -> Vec<Message> {
    let val_start = match find_field_value(msg_json, "content") {
        Some(v) => v,
        None => return Vec::new(),
    };
    if !val_start.starts_with('[') {
        return Vec::new(); // plain string content -- caller handles via extract_message_text
    }

    let mut result = Vec::new();
    walk_json_array_bodies(val_start, |block| {
        let block_type = json_str_field(block, "type").unwrap_or_default();
        match block_type.as_str() {
            "text" => {
                if let Some(text) = json_str_field(block, "text") {
                    if !text.is_empty() {
                        result.push(Message {
                            role: MessageRole::Assistant,
                            content: text,
                        });
                    }
                }
            }
            "thinking" => {
                if let Some(text) = json_str_field(block, "thinking") {
                    if !text.is_empty() {
                        result.push(Message {
                            role: MessageRole::Thinking,
                            content: text,
                        });
                    }
                }
            }
            "toolCall" => {
                let tool_name = json_str_field(block, "name").unwrap_or_else(|| "tool".into());
                // arguments is a JSON object — produce a compact one-line
                // summary based on tool-specific key fields.
                let args_summary = json_extract_object(block, "arguments")
                    .map(|obj| tool_args_summary(&tool_name, &obj))
                    .unwrap_or_default();
                result.push(Message {
                    role: MessageRole::System,
                    content: format!("\u{2699} {}{}", tool_name, args_summary),
                });
            }
            _ => {
                // Unknown block type -- emit as System so it isn't silently lost.
                if let Some(text) =
                    json_str_field(block, "text").or_else(|| json_str_field(block, "thinking"))
                {
                    result.push(Message {
                        role: MessageRole::System,
                        content: format!("[{}] {}", block_type, text),
                    });
                }
            }
        }
    });

    result.retain(|m| !m.content.is_empty());
    result
}

/// Compact one-line summary of tool arguments, tailored per tool name.
///
/// Produces output like:
///   read ~/src/session.rs:1430-1444
///   bash git status
///   write ~/src/app.rs
///   edit ~/src/app.rs
///   web_search "rust egui tutorial"
fn tool_args_summary(tool_name: &str, args: &str) -> String {
    match tool_name {
        "read" => {
            let path = json_str_field(args, "path").unwrap_or_default();
            let offset = json_num_field(args, "offset");
            let limit = json_num_field(args, "limit");
            match (offset, limit) {
                (Some(o), Some(l)) => format!(" {}:{}-{}", path, o, o + l),
                (Some(o), None) => format!(" {}:{}", path, o),
                _ => format!(" {}", path),
            }
        }
        "bash" => {
            // Show the full command — it is the headline, not a preview.
            let cmd = json_str_field(args, "command").unwrap_or_default();
            format!(" {}", cmd)
        }
        "write" | "edit" | "ctx_execute_file" => {
            let path = json_str_field(args, "path").unwrap_or_default();
            format!(" {}", path)
        }
        "web_search" | "tavily-search" => {
            let query = json_str_field(args, "query").unwrap_or_default();
            let preview = truncate_at_char_boundary(&query, 50);
            format!(" \"{}\"", preview)
        }
        "fetch_content" => {
            let url = json_str_field(args, "url").unwrap_or_default();
            let prompt = json_str_field(args, "prompt");
            match prompt {
                Some(p) if !p.is_empty() => {
                    let preview = truncate_at_char_boundary(&p, 40);
                    format!(" {} \"{}\"", url, preview)
                }
                _ => format!(" {}", url),
            }
        }
        "ctx_execute" => {
            let lang = json_str_field(args, "language").unwrap_or_default();
            let code = json_str_field(args, "code").unwrap_or_default();
            let preview = truncate_at_char_boundary(&code, 50);
            format!(" [{}] {}", lang, preview)
        }
        "ctx_search" => {
            let queries = json_extract_array_raw(args, "queries");
            let q_str = queries
                .as_deref()
                .and_then(|a| {
                    let items = split_json_array(a);
                    items.first().map(|q| {
                        let s = json_str_field(q, "").unwrap_or_else(|| q.clone());
                        truncate_at_char_boundary(&s, 40).to_string()
                    })
                })
                .unwrap_or_default();
            format!(" {}", q_str)
        }
        _ => {
            // Generic fallback: first string field value
            let preview = json_str_field(args, "query")
                .or_else(|| json_str_field(args, "command"))
                .or_else(|| json_str_field(args, "content"))
                .or_else(|| json_str_field(args, "path"))
                .or_else(|| json_str_field(args, "url"))
                .or_else(|| json_str_field(args, "message"))
                .unwrap_or_default();
            if preview.is_empty() {
                String::new()
            } else {
                let t = truncate_at_char_boundary(&preview, 60);
                format!(" {}", t)
            }
        }
    }
}

/// Find the start of a field's value in a JSON object (the character right after "key":).
fn find_field_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!("\"{}\":", key);
    let pos = json.find(&pattern)?;
    Some(json[pos + pattern.len()..].trim_start())
}

/// Iterate over each object body in a JSON array string like `[{...}, {...}]`.
/// The callback receives the inner text of each `{...}` (including the braces).
fn walk_json_array_bodies<F: FnMut(&str)>(array_str: &str, mut f: F) {
    let mut pos = 0;
    while pos < array_str.len() {
        let Some(obj_rel) = array_str[pos..].find('{') else {
            break;
        };
        let abs_start = pos + obj_rel;
        let mut d = 0;
        let mut obj_end = 0;
        for (i, c) in array_str[abs_start..].char_indices() {
            match c {
                '{' => d += 1,
                '}' => {
                    d -= 1;
                    if d == 0 {
                        obj_end = abs_start + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        if obj_end == 0 {
            break;
        }
        f(&array_str[abs_start..=obj_end]);
        pos = obj_end + 1;
    }
}

// ── Lightweight JSON helpers (no serde_json dependency) ──────────────

/// Unescape a JSON string value (inverse of json_escape).
/// Converts \n → newline, \" → quote, \\ → backslash, etc.
fn json_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('b') => out.push('\u{08}'),
                Some('f') => out.push('\u{0C}'),
                Some('u') => {
                    // Parse 4 hex digits
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(cp) {
                            out.push(c);
                        }
                    }
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Escape a string for embedding in JSON.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\x20' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Extract a top-level string field value from flat JSON.
/// e.g. json_str_field(r#"{"type":"text_delta","x":"y"}"#, "type") → Some("text_delta")
///
/// Scans for occurrences of `"key":` (with colon) to avoid matching the key name
/// when it appears as a VALUE of another field, e.g. `{"foo":"bar","bar":"baz"}`
/// must match field `"bar":"baz"`, not the value `"bar"` inside `"foo":"bar"`.
fn json_str_field(json: &str, key: &str) -> Option<String> {
    let key_quoted = format!("\"{}\"", key);
    let mut search_from = 0;

    loop {
        // Find next occurrence of the key as a substring
        let found = json[search_from..].find(&key_quoted)?;
        let abs_pos = search_from + found;

        // Check if followed (possibly with whitespace) by `:`
        let after_key = &json[abs_pos + key_quoted.len()..];
        let trimmed = after_key.trim_start();

        if trimmed.starts_with(':') {
            // This is a key → extract the string value
            let after_colon = trimmed[1..].trim_start();
            if after_colon.starts_with('"') {
                let inner = &after_colon[1..];
                let end = find_unescaped_quote(inner)?;
                return Some(json_unescape(&inner[..end]));
            }
            // Not a string value → no match (number, bool, null, object)
            return None;
        }

        // Not followed by `:` → this was a value occurrence, keep searching
        search_from = abs_pos + key_quoted.len();
    }
}

/// Extract a string field from a nested object.
/// e.g. json_nested_str(json, "assistantMessageEvent", "type")
fn json_nested_str(json: &str, outer_key: &str, inner_key: &str) -> Option<String> {
    let outer = json_extract_object(json, outer_key)?;
    json_str_field(&outer, inner_key)
}

/// Extract a boolean field.
fn json_bool_field(json: &str, key: &str) -> bool {
    let pattern = format!("\"{}\"", key);
    let Some(pos) = json.find(&pattern) else {
        return false;
    };
    let after = &json[pos + pattern.len()..];
    let after_colon = match after.trim_start().strip_prefix(':') {
        Some(s) => s,
        None => return false,
    };
    let trimmed = after_colon.trim_start();
    trimmed.starts_with("true")
}

/// Extract a number field as u64.
fn json_num_field(json: &str, key: &str) -> Option<u64> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after = &json[pos + pattern.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    // Read digits
    let num_str: String = after_colon
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().map(|f| f as u64)
}

/// Extract a number field as f64.
fn json_num_field_as_f64(json: &str, key: &str) -> Option<f64> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after = &json[pos + pattern.len()..];
    let after_colon = after.trim_start().strip_prefix(':')?.trim_start();
    let num_str: String = after_colon
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == 'e' || *c == 'E')
        .collect();
    num_str.parse::<f64>().ok()
}

/// Extract the content of a nested JSON object by key.
/// Returns the raw substring including the braces.
fn json_extract_object(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after_key = &json[pos + pattern.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    if !after_colon.starts_with('{') {
        return None;
    }
    // Find matching closing brace
    let mut depth = 0;
    let mut in_string = false;
    let mut escape = false;
    for (i, c) in after_colon.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if in_string => escape = true,
            '"' => in_string = !in_string,
            '{' if !in_string => depth += 1,
            '}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(after_colon[..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract the content of a nested JSON array by key (returns raw array string including brackets).
fn json_extract_array_raw(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let pos = json.find(&pattern)?;
    let after_key = &json[pos + pattern.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    if !after_colon.starts_with('[') {
        return None;
    }
    let mut depth = 0;
    let mut in_string = false;
    let mut escape = false;
    for (i, c) in after_colon.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if in_string => escape = true,
            '"' => in_string = !in_string,
            '[' if !in_string => depth += 1,
            ']' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(after_colon[..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract a top-level array of strings from JSON by key.
/// Parses `"key": ["str1", "str2", ...]`.
fn json_str_array_from(json: &str, key: &str) -> Vec<String> {
    let pattern = format!("\"{}\"", key);
    let Some(pos) = json.find(&pattern) else {
        return Vec::new();
    };
    let after = &json[pos + pattern.len()..];
    let after_colon = match after.trim_start().strip_prefix(':') {
        Some(s) => s.trim_start(),
        None => return Vec::new(),
    };
    if !after_colon.starts_with('[') {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut chars = after_colon[1..].chars().peekable();
    loop {
        // Skip whitespace and commas
        while let Some(&c) = chars.peek() {
            if c == ' ' || c == '\n' || c == '\r' || c == '\t' || c == ',' {
                chars.next();
            } else {
                break;
            }
        }
        match chars.peek() {
            Some(&']') | None => break,
            Some(&'"') => {
                chars.next(); // consume opening "
                let mut s = String::new();
                let mut escape = false;
                for c in chars.by_ref() {
                    if escape {
                        s.push(c);
                        escape = false;
                        continue;
                    }
                    match c {
                        '\\' => escape = true,
                        '"' => break,
                        _ => s.push(c),
                    }
                }
                results.push(s);
            }
            _ => break,
        }
    }
    results
}

/// Split a JSON array string into individual object strings.
fn split_json_array(array_json: &str) -> Vec<String> {
    let mut results = Vec::new();
    let mut depth = 0;
    let mut start = None;
    let mut in_string = false;
    let mut escape = false;
    for (i, c) in array_json.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if in_string => escape = true,
            '"' => in_string = !in_string,
            '{' if !in_string => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start {
                        results.push(array_json[s..=i].to_string());
                    }
                    start = None;
                }
            }
            _ => {}
        }
    }
    results
}

/// Find the position of the next unescaped quote in a string.
fn find_unescaped_quote(s: &str) -> Option<usize> {
    let mut escape = false;
    for (i, c) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' => escape = true,
            '"' => return Some(i),
            _ => {}
        }
    }
    None
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_sessions_unbalanced_bracket_in_preview() {
        // Regression: a preview containing an unbalanced '[' (truncated code,
        // e.g. "ffmpeg [in") must not break the entries-array scan.
        // The old depth-matching parser (string-unaware) parsed 0 entries.
        let mut client = PiRpcClient::new();
        let json = concat!(
            r#"{"type":"init_sessions","entries":["#,
            r#"{"id":"a1","name":"fix rotate","preview":"добавь обработку [in"}"#,
            r#",{"id":"b2","name":"ж","preview":"код {x: 1} тут","timestamp":"2026-09-15","file":"/s/a.jsonl","total_cost":0.5,"last_tokens":1234}"#,
            r#"]}"#
        );
        client.handle_init_sessions(json);
        assert_eq!(client.history.len(), 2, "both entries must parse");
        assert_eq!(client.history[0].id, "a1");
        assert_eq!(client.history[0].preview, "добавь обработку [in");
        assert_eq!(client.history[1].id, "b2");
        assert_eq!(client.history[1].timestamp, "2026-09-15");
        assert_eq!(client.history[1].total_cost, 0.5);
        assert_eq!(client.history[1].last_tokens, 1234);
    }

    #[test]
    fn init_sessions_braces_and_quotes_in_preview() {
        // Escaped quotes and balanced/unbalanced braces inside strings.
        let mut client = PiRpcClient::new();
        let json = concat!(
            r#"{"type":"init_sessions","entries":["#,
            r#"{"id":"x","name":"quote \"test\" ok","preview":"say \"hi\" {"}"#,
            r#",{"id":"y","name":"n2","preview":"}"}"#,
            r#"]}"#
        );
        client.handle_init_sessions(json);
        assert_eq!(client.history.len(), 2);
        assert_eq!(client.history[0].id, "x");
        assert_eq!(client.history[1].preview, "}");
    }

    #[test]
    fn test_json_escape() {
        assert_eq!(json_escape(r#"hello "world""#), r#"hello \"world\""#);
        assert_eq!(json_escape("line\nbreak"), r"line\nbreak");
    }

    #[test]
    fn test_json_str_field() {
        let json = r#"{"type":"text_delta","index":0,"delta":"Hello"}"#;
        assert_eq!(json_str_field(json, "type"), Some("text_delta".into()));
        assert_eq!(json_str_field(json, "delta"), Some("Hello".into()));
    }

    #[test]
    fn test_json_str_field_utf8() {
        // Russian text
        let json = r#"{"name":"привет мир","value":"тест"}"#;
        assert_eq!(json_str_field(json, "name"), Some("привет мир".into()));
        assert_eq!(json_str_field(json, "value"), Some("тест".into()));
        // Mixed ASCII and UTF-8
        let json2 = r#"{"type":"text","text":"нужно исправить"}"#;
        assert_eq!(
            json_str_field(json2, "text"),
            Some("нужно исправить".into())
        );
    }

    #[test]
    fn test_json_nested_str() {
        let json = r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"Hi"}}"#;
        assert_eq!(
            json_nested_str(json, "assistantMessageEvent", "type"),
            Some("text_delta".into())
        );
        assert_eq!(
            json_nested_str(json, "assistantMessageEvent", "delta"),
            Some("Hi".into())
        );
    }

    #[test]
    fn test_json_bool_field() {
        assert!(json_bool_field(r#"{"willRetry":true}"#, "willRetry"));
        assert!(!json_bool_field(r#"{"willRetry":false}"#, "willRetry"));
        assert!(!json_bool_field(r#"{"other":true}"#, "willRetry"));
    }

    #[test]
    fn test_json_num_field() {
        let json = r#"{"input":100,"output":50,"cacheRead":0.3}"#;
        assert_eq!(json_num_field(json, "input"), Some(100));
        assert_eq!(json_num_field(json, "output"), Some(50));
    }

    #[test]
    fn test_json_extract_object() {
        let json = r#"{"message":{"role":"assistant","usage":{"input":100}}}"#;
        let obj = json_extract_object(json, "usage").unwrap();
        assert_eq!(json_num_field(&obj, "input"), Some(100));
    }

    #[test]
    fn test_model_display() {
        let m = Model::new("anthropic", "claude-sonnet-4");
        assert_eq!(m.display_name(), "anthropic/claude-sonnet-4");
        assert_eq!(m.to_string(), "anthropic/claude-sonnet-4");
    }

    #[test]
    fn test_token_usage_display() {
        // Live session with usage + cost + context window
        let tu = TokenUsage {
            used: 42000,
            limit: 200000,
            cost_usd: 0.12,
        };
        assert_eq!(tu.display_short(), "42k/200k (21%) $0.12");
        let tu_m = TokenUsage {
            used: 42000,
            limit: 2_000_000,
            cost_usd: 0.12,
        };
        assert_eq!(tu_m.display_short(), "42k/2M (2%) $0.12");
        let tu2 = TokenUsage {
            used: 42000,
            limit: 50000,
            cost_usd: 0.12,
        };
        assert_eq!(tu2.display_short(), "42k/50k (84%) $0.12");
        // No data at all
        let tu_none = TokenUsage {
            used: 0,
            limit: 0,
            cost_usd: 0.0,
        };
        assert_eq!(tu_none.display_short(), "\u{2014}");
        // Historical session: tokens from relay + context window + cost
        let tu_hist = TokenUsage {
            used: 191000,
            limit: 1_000_000,
            cost_usd: 3.15,
        };
        assert_eq!(tu_hist.display_short(), "191k/1M (19%) $3.15");
        // Historical session: only cost known (no tokens, no limit)
        let tu_cost_only = TokenUsage {
            used: 0,
            limit: 0,
            cost_usd: 0.87,
        };
        assert_eq!(tu_cost_only.display_short(), "$0.87");
        // No usage yet, just context window
        let tu_limit = TokenUsage {
            used: 0,
            limit: 200000,
            cost_usd: 0.0,
        };
        assert_eq!(tu_limit.display_short(), "200k");
    }

    #[test]
    fn test_extract_message_text_string() {
        // User message: content is a plain string
        let json = r#"{"role":"user","content":"Hello!"}"#;
        assert_eq!(extract_message_text(json), "Hello!");
    }

    #[test]
    fn test_extract_message_text_array_text_only() {
        // Assistant message with only text blocks
        let json = r#"{"role":"assistant","content":[{"type":"text","text":"Line 1"},{"type":"text","text":"Line 2"}]}"#;
        assert_eq!(extract_message_text(json), "Line 1\nLine 2");
    }

    #[test]
    fn test_extract_message_text_with_toolcall() {
        // Assistant message with text + toolCall
        let json = r#"{"role":"assistant","content":[{"type":"text","text":"I'll run bash"},{"type":"toolCall","name":"bash","arguments":{"command":"ls"}},{"type":"text","text":"Done!"}]}"#;
        let result = extract_message_text(json);
        assert_eq!(result, "I'll run bash\n[bash]\nDone!");
    }

    #[test]
    fn test_extract_message_text_with_thinking() {
        // Assistant message with thinking + text
        let json = r#"{"role":"assistant","content":[{"type":"thinking","thinking":"Let me think..."},{"type":"text","text":"My answer."}]}"#;
        let result = extract_message_text(json);
        assert!(result.contains("💭"));
        assert!(result.contains("Let me think..."));
        assert!(result.contains("My answer."));
    }

    #[test]
    fn test_extract_message_text_toolresult() {
        // ToolResult with array content
        // json_str_field now unescapes \n → actual newline
        let json = r#"{"role":"toolResult","toolCallId":"call1","toolName":"bash","content":[{"type":"text","text":"file1.rs\nfile2.rs"}]}"#;
        assert_eq!(extract_message_text(json), "file1.rs\nfile2.rs",);
    }

    #[test]
    fn test_json_unescape() {
        assert_eq!(json_unescape(r#"hello\nworld"#), "hello\nworld");
        assert_eq!(json_unescape(r#"say \"hi\""#), "say \"hi\"");
        assert_eq!(json_unescape(r#"back\\slash"#), "back\\slash");
        assert_eq!(json_unescape(r#"tab\there"#), "tab\there");
    }

    #[test]
    fn truncate_at_char_boundary_never_panics_on_multibyte() {
        // Pure 3-byte chars: 300 is a boundary (300 % 3 == 0).
        let s = "中".repeat(200);
        assert_eq!(truncate_at_char_boundary(&s, 300).len(), 300);
        // Mixed widths: 1 latin byte then 2-byte Cyrillic — 300 lands mid-char.
        let m = format!("a{}", "д".repeat(200));
        let t = truncate_at_char_boundary(&m, 300);
        assert!(t.len() <= 300);
        assert!(t.is_char_boundary(t.len()));
        // Should NOT panic; result is valid UTF-8.
        assert!(std::str::from_utf8(t.as_bytes()).is_ok());
        // Short string returned as-is.
        assert_eq!(truncate_at_char_boundary("hello", 300), "hello");
        assert_eq!(truncate_at_char_boundary("", 10), "");
    }

    #[test]
    fn session_page_slice_survives_shrinking_list() {
        // Mirrors draw_session_view's clamp: a stale scroll must never produce
        // an invalid `messages[start..end]` slice.
        const PAGE_SIZE: usize = crate::theme::SESSION_PAGE_SIZE;
        let lens = [0usize, 1, 4, 5, 8, 10];
        for n in lens {
            let max_first = n.saturating_sub(1) / PAGE_SIZE;
            for scroll in [0, 1, 2, 3, 5] {
                let s = scroll.min(max_first);
                let start = s * PAGE_SIZE;
                let end = (start + PAGE_SIZE).min(n);
                assert!(
                    start <= end && end <= n,
                    "n={n} scroll={scroll} -> {start}..{end}"
                );
            }
        }
    }

    #[test]
    fn parse_large_get_messages_response() {
        // Real relay response for a 3.9MB session file (1138 messages, 1.77MB JSON).
        // Guards against the "stuck on Loading session…" regression: the parser
        // must locate `command`, extract `data`, and split all messages in time.
        let path = "/tmp/gm_response_line0.json";
        let json = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(_) => {
                eprintln!("skip: {} not present", path);
                return;
            }
        };
        let t0 = std::time::Instant::now();

        // 1. command match — this is the gate that runs handle_get_messages_response
        let command = json_str_field(&json, "command");
        assert_eq!(
            command.as_deref(),
            Some("get_messages"),
            "command must be get_messages"
        );

        // 2. extract data object
        let data = json_extract_object(&json, "data").expect("data object");

        // 3. extract messages array
        let arr = json_extract_array_raw(&data, "messages").expect("messages array");

        // 4. split into message objects
        let msgs = split_json_array(&arr);
        eprintln!("parsed {} messages in {:?}", msgs.len(), t0.elapsed());

        // 5. per-message extraction (role + text) must not panic on multibyte/code
        let mut total = 0usize;
        for m in &msgs {
            let _role = json_str_field(m, "role");
            let _text = extract_message_text(m);
            total += 1;
        }
        assert_eq!(total, msgs.len());
        assert!(
            msgs.len() > 1000,
            "expected 1138 messages, got {}",
            msgs.len()
        );
    }

    /// With no dispatcher running, connect_by_cwd must NOT spawn anything —
    /// it puts the client into an error state whose message tells the user to
    /// start the dispatcher. (The dispatcher path is exercised manually via
    /// `pi_dispatcher.py`.)
    #[test]
    fn connect_by_cwd_errors_when_dispatcher_unreachable() {
        // Point the client at a port where nothing listens.
        let mut rpc = PiRpcClient::with_config(RpcConfig {
            host: "127.0.0.1".to_string(),
            port: 1, // nothing listens on port 1
            pi_cmd: String::new(),
        });
        rpc.connect_by_cwd("/tmp/some-project");
        assert!(
            matches!(&rpc.state, RpcState::Error(e) if e.contains("dispatcher not running")),
            "expected dispatcher-not-running error, got {:?}",
            rpc.state
        );
        assert!(
            rpc.stream.is_none(),
            "must not have connected without a dispatcher"
        );
    }

    /// Regression: switching projects must NOT send `abort` to the old
    /// harness — the agent turn on the Mac keeps running regardless of the
    /// client. We can't spin a real harness here, so assert at the state
    /// level: detach_session (used by connect_by_cwd) finalizes streaming
    /// display WITHOUT touching DisplayState (close_session → cancel →
    /// DisplayState::Cancelled + outgoing abort frame).
    #[test]
    fn status_check_syncs_stale_local_status() {
        let mut rpc = PiRpcClient::with_config(RpcConfig {
            host: "127.0.0.1".to_string(),
            port: 1,
            pi_cmd: String::new(),
        });

        // Case 1: local says Working, daemon says idle → sync to Done.
        rpc.current_session = Some(Session::new_pending("sess-0001"));
        rpc.display_state = DisplayState::Thinking;
        rpc.streaming_active = true;
        rpc.pending_status_check_prompt = Some("тест".to_string());
        let json = r#"{"id":"status-check","type":"response","command":"get_state","success":true,"data":{"isStreaming":false}}"#;
        rpc.handle_status_check_response(json);
        assert_eq!(
            rpc.current_session.as_ref().unwrap().status,
            SessionStatus::Done,
            "stale Working must sync to Done when daemon is idle"
        );
        assert!(!rpc.streaming_active, "stale streaming display must be finalized");
        let (text, streaming) = rpc.take_status_check_result().unwrap();
        assert_eq!(text, "тест");
        assert!(!streaming, "daemon idle → direct send, no menu");

        // Case 2: local says Done, daemon says streaming → sync to Working.
        rpc.current_session = Some(Session {
            id: "sess-0002".into(),
            title: String::new(),
            status: SessionStatus::Done,
            messages: vec![],
            scroll_position: 0,
        });
        rpc.pending_status_check_prompt = Some("вопрос".to_string());
        let json = r#"{"id":"status-check","type":"response","command":"get_state","success":true,"data":{"isStreaming":true}}"#;
        rpc.handle_status_check_response(json);
        assert_eq!(
            rpc.current_session.as_ref().unwrap().status,
            SessionStatus::Working,
            "stale Done must sync to Working when daemon streams"
        );
        let (text, streaming) = rpc.take_status_check_result().unwrap();
        assert_eq!(text, "вопрос");
        assert!(streaming, "daemon streaming → Steer/Follow-up menu");

        // Case 3: late response after timeout fallback is ignored.
        rpc.handle_status_check_response(json);
        assert!(rpc.take_status_check_result().is_none(), "no stash → no result");
    }

    #[test]
    fn detach_session_does_not_abort() {
        let mut rpc = PiRpcClient::with_config(RpcConfig {
            host: "127.0.0.1".to_string(),
            port: 1,
            pi_cmd: String::new(),
        });
        // Simulate an in-flight streaming turn.
        rpc.streaming_active = true;
        rpc.streaming_text = "partial answer".to_string();
        rpc.display_state = DisplayState::AssistantText;

        rpc.detach_session();

        assert!(!rpc.streaming_active, "streaming display must be finalized");
        assert!(rpc.current_session.is_none(), "local session cleared");
        // The key assertion: DisplayState is untouched by detach —
        // close_session/cancel would have set it to Cancelled (and sent
        // an abort frame to the harness).
        assert_eq!(
            rpc.display_state,
            DisplayState::AssistantText,
            "detach must not cancel/abort the in-flight turn"
        );
    }

    #[test]
    fn extract_content_blocks_splits_types() {
        // Assistant message with thinking + text + toolCall — each block
        // must become a separate Message with the correct role.
        let json = r#"{"role":"assistant","content":[{"type":"thinking","thinking":"Let me think..."},{"type":"text","text":"Here is my answer."},{"type":"toolCall","name":"bash","arguments":{"command":"ls"}}]}"#;
        let blocks = extract_content_blocks(json);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].role, MessageRole::Thinking);
        assert!(blocks[0].content.contains("Let me think"));
        assert_eq!(blocks[1].role, MessageRole::Assistant);
        assert_eq!(blocks[1].content, "Here is my answer.");
        assert_eq!(blocks[2].role, MessageRole::System);
        assert!(blocks[2].content.starts_with("\u{2699}"));
        assert!(blocks[2].content.contains("bash"));
    }

    #[test]
    fn extract_content_blocks_empty_for_plain_string() {
        // User/plain-string messages — must return empty (caller falls back to extract_message_text).
        let json = r#"{"role":"user","content":"Hello!"}"#;
        let blocks = extract_content_blocks(json);
        assert!(blocks.is_empty());
    }

    #[test]
    fn test_json_str_array_from() {
        let json =
            r#"{"type":"project_dirs","dirs":["/home/user/proj1","/home/user/proj2","/other"]}"#;
        let arr = json_str_array_from(json, "dirs");
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0], "/home/user/proj1");
        assert_eq!(arr[1], "/home/user/proj2");
        assert_eq!(arr[2], "/other");
    }

    #[test]
    fn test_json_str_array_from_empty() {
        let json = r#"{"type":"project_dirs","dirs":[]}"#;
        let arr = json_str_array_from(json, "dirs");
        assert!(arr.is_empty());
    }

    #[test]
    fn test_json_str_array_from_missing_key() {
        let json = r#"{"type":"project_dirs"}"#;
        let arr = json_str_array_from(json, "dirs");
        assert!(arr.is_empty());
    }

    #[test]
    fn test_json_str_array_from_with_escapes() {
        // Path with a space (no escaping needed) and unicode
        let json = r#"{"dirs":["/home/user/My Projects","/home/user/Проект"]}"#;
        let arr = json_str_array_from(json, "dirs");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0], "/home/user/My Projects");
        assert_eq!(arr[1], "/home/user/Проект");
    }
}
