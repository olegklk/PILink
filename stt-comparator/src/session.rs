// PI Link — session types and PI RPC thin client.
//
// Defines the data model for sessions, messages, models, and a stub
// PI RPC client. The RPC layer will be connected to the real PI daemon
// protocol once the wire format is confirmed.

use std::fmt;

// ── Models ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub provider: String,
    pub model: String,
}

impl Model {
    pub fn new(provider: &str, model: &str) -> Self {
        Self { provider: provider.into(), model: model.into() }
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

// ── Token usage ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct TokenUsage {
    pub used: u64,       // tokens used this session
    pub limit: u64,      // model context limit
    pub cost_usd: f64,   // approximate cost in USD
}

impl TokenUsage {
    pub fn display_short(&self) -> String {
        if self.limit >= 1_000_000 {
            format!("{:.0}k/{}M {:.2}$",
                self.used as f64 / 1000.0,
                self.limit / 1_000_000,
                self.cost_usd)
        } else {
            format!("{:.0}k/{:.0}k {:.2}$",
                self.used as f64 / 1000.0,
                self.limit as f64 / 1000.0,
                self.cost_usd)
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
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub status: SessionStatus,
    pub messages: Vec<Message>,
    pub scroll_position: usize,  // page offset for session viewer
}

impl Session {
    pub fn new_pending(id: &str) -> Self {
        Self {
            id: id.into(),
            title: String::new(),
            status: SessionStatus::Working,
            messages: vec![Message {
                role: MessageRole::System,
                content: "Starting session…".into(),
            }],
            scroll_position: 0,
        }
    }
}

// ── PI RPC Client ───────────────────────────────────────────────────────
//
// Stub implementation. The real protocol will communicate with the PI
// daemon (possibly via WebSocket or Unix socket). For now we simulate
// session lifecycle so the UI can be developed independently.

#[derive(Clone, Debug, PartialEq)]
pub enum RpcState {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

pub struct PiRpcClient {
    state: RpcState,
    current_model: Model,
    available_models: Vec<Model>,
    token_usage: TokenUsage,
    current_session: Option<Session>,
    session_counter: u32,
}

impl PiRpcClient {
    pub fn new() -> Self {
        let models = vec![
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
        ];
        Self {
            state: RpcState::Connecting,
            current_model: Model::new("anthropic", "claude-sonnet-4"),
            available_models: models,
            token_usage: TokenUsage::default(),
            current_session: None,
            session_counter: 0,
        }
    }

    pub fn state(&self) -> &RpcState { &self.state }
    pub fn current_model(&self) -> &Model { &self.current_model }
    pub fn set_model(&mut self, model: Model) {
        self.current_model = model;
        // Reset token usage on model change
        self.token_usage = TokenUsage::default();
    }

    pub fn available_models(&self) -> &[Model] { &self.available_models }
    pub fn token_usage(&self) -> &TokenUsage { &self.token_usage }
    pub fn current_session(&self) -> Option<&Session> { self.current_session.as_ref() }
    pub fn has_session(&self) -> bool { self.current_session.is_some() }

    /// Start a new session with the given prompt.
    /// In real RPC this would send the prompt to PI and start streaming.
    pub fn start_session(&mut self, prompt: &str) {
        self.session_counter += 1;
        let id = format!("sess-{:04}", self.session_counter);
        let title = if prompt.len() > 60 {
            format!("{}…", &prompt[..57])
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
                    content: "[RPC stub] Processing your request…".to_string(),
                },
            ],
            scroll_position: 0,
        });
        // Simulate token usage
        self.token_usage.used = 4200;
        self.token_usage.limit = 200000;
        self.token_usage.cost_usd = 0.12;
    }

    /// Send a follow-up message in the current session.
    pub fn send_message(&mut self, content: &str) {
        if let Some(ref mut session) = self.current_session {
            session.messages.push(Message {
                role: MessageRole::User,
                content: content.to_string(),
            });
            session.messages.push(Message {
                role: MessageRole::Assistant,
                content: format!("[RPC stub] Response to: {}", content),
            });
            self.token_usage.used += 1500;
            self.token_usage.cost_usd += 0.05;
        }
    }

    /// Poll state transitions (in real RPC this would process events).
    pub fn poll(&mut self) {
        if self.state == RpcState::Connecting {
            // Simulate connection after startup
            self.state = RpcState::Connected;
        }
        // Simulate session finishing after some time
        if let Some(ref mut session) = self.current_session {
            let msg_count = session.messages.len();
            if session.status == SessionStatus::Working && msg_count > 2 {
                session.status = SessionStatus::Done;
            }
        }
    }

    pub fn close_session(&mut self) {
        self.current_session = None;
    }
}
