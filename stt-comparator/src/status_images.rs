// PI Link — status images for SessionView header.
//
// Loads PNG images at startup and stores them as egui TextureHandles.
// The visual state (DisplayState) is broader than just agent status
// (SessionStatus) — it encompasses system-level states like loading
// history, connecting, etc.  System states override agent states so
// the user always sees the most relevant visual feedback.
//
// For example, when session messages are loading we show assistant_small.png
// (the fish holding a list) instead of the agent's SessionStatus image,
// because the dominant user-facing activity is "reading the session history".

use eframe::egui;

/// Paths to status images (relative to crate root via include_bytes!).
/// All images are in Images/small_93x124/ directory.
const IMG_IDLE: &[u8]     = include_bytes!("../../Images/small_93x124/idle_thinking_small.png");
const IMG_WORKING: &[u8]  = include_bytes!("../../Images/small_93x124/thinking_small.png");
const IMG_WAITING: &[u8]  = include_bytes!("../../Images/small_93x124/waiting_small.png");
const IMG_DONE: &[u8]     = include_bytes!("../../Images/small_93x124/found_it_small.png");
const IMG_READING: &[u8]  = include_bytes!("../../Images/small_93x124/reading_small.png");
const IMG_TOOLS: &[u8]    = include_bytes!("../../Images/small_93x124/tools_small.png");
const IMG_ASSISTANT: &[u8] = include_bytes!("../../Images/small_93x124/assistant_small.png");
const IMG_DEBUG: &[u8]    = include_bytes!("../../Images/small_93x124/debug_small.png");

/// Talking animation frames (300x400 pixel art, nearest-neighbor scaled).
/// Played in a loop when assistant text is streaming (DisplayState::AssistantText).
const TALKING_FRAMES: &[&[u8]] = &[
    include_bytes!("../../Images/animations/talking/frame0.png"),
    include_bytes!("../../Images/animations/talking/frame1.png"),
    include_bytes!("../../Images/animations/talking/frame2.png"),
    include_bytes!("../../Images/animations/talking/frame3.png"),
    include_bytes!("../../Images/animations/talking/frame4.png"),
    include_bytes!("../../Images/animations/talking/frame5.png"),
    include_bytes!("../../Images/animations/talking/frame6.png"),
    include_bytes!("../../Images/animations/talking/frame7.png"),
    include_bytes!("../../Images/animations/talking/frame8.png"),
];

/// Frames per second for the talking animation loop.
const TALKING_FPS: f64 = 12.0;

/// Broader display state — tracks real-time streaming activity, not just
/// the coarse SessionStatus (Working/WaitingInput/Done).
///
/// The state is updated by PiRpcClient as streaming events arrive:
///   - thinking_start  → Thinking
///   - text_start      → AssistantText
///   - toolcall_start  → ToolRead | ToolBash | ToolOther  (by tool name)
///   - agent_end       → Done
///
/// The state persists until a *different* block type or tool call starts.
/// Consecutive calls of the same tool keep the same image (e.g. two
/// `read` calls in a row stay as ToolRead throughout).
///
/// System states (LoadingHistory) override streaming states.
///
/// Image mapping:
///   Thinking       → thinking_small     (streaming thinking block)
///   AssistantText  → assistant_small    (streaming assistant text / reading messages)
///   ToolRead       → reading_small      (read tool call + results)
///   ToolBash       → debug_small        (bash tool call)
///   ToolOther      → tools_small        (other tool calls)
///   WaitingInput   → waiting_small      (waiting for user input)
///   Done           → found_it_small     (final result)
///   LoadingHistory → assistant_small    (loading session messages)
#[derive(Clone, Debug, PartialEq)]
pub enum DisplayState {
    // ── Streaming states (updated in real-time from events) ──
    /// Streaming a thinking block (thinking_start → thinking_end).
    Thinking,
    /// Streaming assistant text (text_start → text_end).
    AssistantText,
    /// Tool `read` call (toolcall_start name="read" → next block change).
    ToolRead,
    /// Tool `bash` call (toolcall_start name="bash" → next block change).
    ToolBash,
    /// Other tool call (toolcall_start name=anything_else → next block change).
    ToolOther,
    // ── Terminal / stable states ──
    /// Waiting for user input (SessionStatus::WaitingUserInput).
    WaitingInput,
    /// Agent finished — final result delivered.
    Done,
    /// Session was cancelled by the user (abort).
    Cancelled,
    // ── System states (override streaming states when active) ──
    /// Loading session messages from relay (switch_session + get_messages).
    LoadingHistory,
}

impl DisplayState {
    /// Resolve the final display state, applying system overrides.
    ///
    /// The `tracked` state comes from PiRpcClient (updated by streaming events).
    /// System states like `loading_history` override it.
    pub fn resolve(tracked: &DisplayState, loading_history: bool) -> Self {
        if loading_history {
            DisplayState::LoadingHistory
        } else {
            tracked.clone()
        }
    }

    /// Human-readable label for the status text zone in the header.
    pub fn label(&self) -> &str {
        match self {
            DisplayState::Thinking => "Thinking",
            DisplayState::AssistantText => "Responding",
            DisplayState::ToolRead => "Reading",
            DisplayState::ToolBash => "Debug",
            DisplayState::ToolOther => "Tools",
            DisplayState::WaitingInput => "Waiting Input",
            DisplayState::Done => "Done",
            DisplayState::Cancelled => "Cancelled",
            DisplayState::LoadingHistory => "Loading…",
        }
    }

    /// Status text color category — maps to the same color scheme as before.
    pub fn status_color_kind(&self) -> StatusColorKind {
        match self {
            DisplayState::Thinking
            | DisplayState::AssistantText
            | DisplayState::ToolRead
            | DisplayState::ToolBash
            | DisplayState::ToolOther
            | DisplayState::LoadingHistory => StatusColorKind::Working,
            DisplayState::WaitingInput => StatusColorKind::Waiting,
            DisplayState::Done => StatusColorKind::Done,
            DisplayState::Cancelled => StatusColorKind::Done,
        }
    }
}

/// Coarse color category for the status text zone.
/// Maps to the existing STATUS_WORKING / STATUS_WAITING / STATUS_DONE colors.
pub enum StatusColorKind {
    Working,
    Waiting,
    Done,
}

/// Manages loaded status image textures.
pub struct StatusImages {
    pub idle: egui::TextureHandle,
    pub working: egui::TextureHandle,
    pub waiting: egui::TextureHandle,
    pub done: egui::TextureHandle,
    pub reading: egui::TextureHandle,
    pub tools: egui::TextureHandle,
    pub assistant: egui::TextureHandle,
    pub debug: egui::TextureHandle,
    /// Talking animation frames (looped during AssistantText streaming).
    pub talking_frames: Vec<egui::TextureHandle>,
}

impl StatusImages {
    /// Load all status images from embedded PNG bytes.
    /// Must be called after egui context is available (in App::new or first frame).
    pub fn load(ctx: &egui::Context) -> Self {
        let talking_frames = TALKING_FRAMES
            .iter()
            .enumerate()
            .map(|(i, bytes)| load_png_nearest(ctx, bytes, &format!("talking_frame{}", i)))
            .collect();

        Self {
            idle:      load_png(ctx, IMG_IDLE, "status_idle"),
            working:   load_png(ctx, IMG_WORKING, "status_working"),
            waiting:   load_png(ctx, IMG_WAITING, "status_waiting"),
            done:      load_png(ctx, IMG_DONE, "status_done"),
            reading:   load_png(ctx, IMG_READING, "status_reading"),
            tools:     load_png(ctx, IMG_TOOLS, "status_tools"),
            assistant: load_png(ctx, IMG_ASSISTANT, "status_assistant"),
            debug:     load_png(ctx, IMG_DEBUG, "status_debug"),
            talking_frames,
        }
    }

    /// Get the texture for a given display state.
    ///
    /// This is the primary lookup — takes a DisplayState (which already
    /// accounts for system-level overrides) and returns the right image.
    ///
    /// For AssistantText this returns the static fallback; use
    /// `talking_frame(time)` to get the animated frame instead.
    pub fn for_display_state(&self, state: &DisplayState) -> &egui::TextureHandle {
        match state {
            DisplayState::Thinking => &self.working,
            DisplayState::AssistantText => &self.assistant,
            DisplayState::ToolRead => &self.reading,
            DisplayState::ToolBash => &self.debug,
            DisplayState::ToolOther => &self.tools,
            DisplayState::WaitingInput => &self.waiting,
            DisplayState::Done => &self.done,
            DisplayState::Cancelled => &self.debug,
            DisplayState::LoadingHistory => &self.assistant,
        }
    }

    /// Get the current talking animation frame for a given time.
    /// Returns the static assistant image if no frames are loaded.
    pub fn talking_frame(&self, time: f64) -> &egui::TextureHandle {
        if self.talking_frames.is_empty() {
            return &self.assistant;
        }
        let idx = ((time * TALKING_FPS) as usize) % self.talking_frames.len();
        &self.talking_frames[idx]
    }
}

/// Decode a PNG from embedded bytes and create an egui texture.
fn load_png(ctx: &egui::Context, bytes: &[u8], name: &str) -> egui::TextureHandle {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("Failed to decode status PNG")
        .to_rgba8();
    let (w, h) = img.dimensions();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR)
}

/// Decode a PNG from embedded bytes and create an egui texture with
/// NEAREST-neighbor filtering.  Used for pixel-art animation frames where
/// linear interpolation would blur the pixels.
fn load_png_nearest(ctx: &egui::Context, bytes: &[u8], name: &str) -> egui::TextureHandle {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("Failed to decode talking animation PNG")
        .to_rgba8();
    let (w, h) = img.dimensions();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, color_image, egui::TextureOptions::NEAREST)
}
