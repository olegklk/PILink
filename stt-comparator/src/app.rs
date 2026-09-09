// PI Link — App state machine with mode management.
//
// Modes:
//   Dashboard — main hub with focusable sections
//   NewSession — voice input for new prompt, draft support
//   SessionView — full-screen session log viewer
//   ModelSelector — scrollable model list
//   AnswerSelector — fullscreen answer to a PI question (extension_ui_request)

use eframe::egui;
use std::cmp;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::time::Instant;

use crate::context_menu;
use crate::cursor_list::CursorList;
use crate::dashboard::{Dashboard, DashboardSection};
use crate::hint_bar::{
    hint_project, hint_select_back, hint_session_text, hint_text_mac, hint_voice, HintBar,
    HintButton,
};
use crate::model_selector::ModelSelector;
use crate::provider_selector::ProviderSelector;

use crate::answer_selector::{AnswerPhase, AnswerState};
use crate::session::DialogMethod;
use crate::on_screen_keyboard::{OskState, KEYBOARD_ROWS};
use crate::project_manager::ProjectManager;
use crate::screen_header::ScreenHeader;
use crate::session::{Model, PiRpcClient};
use crate::sessions_view::SessionsView;
use crate::status_images::{DisplayState, StatusImages};
use crate::stt::{kill_stt_server, SttPhase};
use crate::theme::*;
use crate::voice_input::VoiceInput;

// ── Warmup period ───────────────────────────────────────────────────
/// Ignore keyboard input during the first 3 seconds after startup.
const WARMUP_SECS: f32 = 3.0;

// ── Dialog dimensions ─────────────────────────────────────────────
/// Width of the "clear input" confirmation dialog.
const DIALOG_WIDTH_CLEAR: f32 = 360.0;

// ── Mode enum ───────────────────────────────────────────────────────────

pub enum Mode {
    Dashboard,
    NewSession,
    SessionView,
    /// Step 1: pick a provider (anthropic, openai, google, …)
    ProviderSelector,
    /// Step 2: pick a model from the selected provider
    ModelSelector,
    SessionsView,
    ProjectSelector,
    KeyboardInput,
    /// Text/voice input for sending a follow-up or new prompt from SessionView.
    TextInput,
    /// Fullscreen answer to a PI question (ask_user_question and other
    /// extension_ui_request dialogs). State lives in `App::answer`.
    AnswerSelector,
}

// ── Dialogs ─────────────────────────────────────────────────────────────

enum Dialog {
    None,
    ClearConfirm {
        target: ClearTarget,
    },
    /// Context menu for a project in the ProjectSelector list.
    /// `project_index` — index into `recent_projects()`.
    /// `menu` — stateful widget that owns cursor and reads keyboard input.
    ProjectManage {
        project_index: usize,
        menu: context_menu::ContextMenu,
    },
    /// Dialog asking how to send a message while agent is working.
    /// `menu` — stateful widget that owns cursor and reads keyboard input.
    /// `pending_text` — the text to send after the user chooses.
    SendAsSteerOrFollowUp {
        menu: context_menu::ContextMenu,
        pending_text: String,
    },
    /// Context menu for the text/voice input screen (NewSession / TextInput).
    /// Opened with Tab on Mac, Y on Anbernic. Holds Clear / Send entries so
    /// the typing keys (X, Y, Backspace) are never hijacked by global actions.
    InputActions {
        menu: context_menu::ContextMenu,
        target: InputMenuTarget,
    },
    /// Global settings menu (Tab on Mac, Select on Anbernic).
    /// Contains: Theme (disabled), Host IP (info).
    Settings {
        menu: context_menu::ContextMenu,
    },
}

/// Which input screen an `InputActions` menu was opened from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputMenuTarget {
    /// New prompt screen (Mode::NewSession).
    NewSession,
    /// Follow-up screen opened from SessionView (Mode::TextInput).
    FollowUp,
    /// On-screen keyboard path input (Mode::KeyboardInput).
    KeyboardPath,
    /// Free-form answer inside AnswerSelector (custom answer / input dialog).
    Answer,
}

enum ClearTarget {
    NewSessionInput,
}

// ── App ─────────────────────────────────────────────────────────────────

pub struct App {
    born: Instant,
    mode: Mode,
    dashboard: Dashboard,
    rpc: PiRpcClient,
    /// Voice input component for NewSession mode (rebuilt when entering the mode).
    new_session_input: Option<VoiceInput>,
    /// Fallback text buffer when VoiceInput (STT) is not available (e.g. on Mac).
    text_input_buffer: Option<String>,
    /// Whether text edit should request focus on next frame.
    text_edit_needs_focus: bool,
    /// Draft text (saved when exiting NewSession with unsent text).
    draft: Option<String>,
    /// Draft text for follow-up input (saved when exiting TextInput without sending).
    followup_draft: Option<String>,
    /// Provider selector component (step 1 of model selection).
    provider_selector: ProviderSelector,
    /// Cached list of unique providers (refreshed when entering ProviderSelector).
    cached_providers: Vec<String>,
    /// The provider chosen on step 1; used to filter models on step 2.
    selected_provider: Option<String>,
    /// When true, ProviderSelector was opened from SessionView and should return
    /// there after the full provider→model flow (instead of Dashboard).
    provider_selector_from_session: bool,
    /// Model selector component (step 2 of model selection).
    model_selector: ModelSelector,
    /// Cursor list for SessionsView.
    sessions_list: CursorList,
    /// Current dialog overlay.
    dialog: Dialog,
    /// Project manager — tracks recent projects and the current working directory.
    project_manager: ProjectManager,
    /// On-screen keyboard state (used in KeyboardInput mode for path input).
    osk_state: OskState,
    /// Cursor index in the ProjectSelector list.
    project_selector_cursor: usize,
    /// Draft text for the path input field (saved when exiting KeyboardInput without confirming).
    path_draft: Option<String>,
    /// Cached per-project harness running flags (refreshed from the dispatcher).
    harness_running: HashMap<String, bool>,
    /// When the harness-running cache was last refreshed.
    harness_running_at: Option<Instant>,
    /// Whether the dispatcher answered the last harness_list ping. When false
    /// the project selector shows a "start the dispatcher" banner.
    dispatcher_alive: bool,
    /// Voice input component for TextInput mode (follow-up from SessionView).
    text_input: Option<VoiceInput>,
    /// Fallback text buffer for TextInput mode (Mac keyboard input).
    text_followup_buffer: Option<String>,
    /// Vertical scroll offset for the SessionView ScrollArea (set by keyboard ↑/↓/Q/Z).
    session_scroll_offset: f32,
    /// Pixel height of one "page" in SessionView (set during layout each frame).
    session_page_step: f32,
    /// When true, SessionView auto-scrolls to the bottom every frame.
    /// Set when a session is opened; cleared when the user scrolls up manually.
    session_auto_scroll_bottom: bool,
    /// When true, waiting for historical session messages to finish loading
    /// before enabling auto-scroll.  Set on load_session_messages; cleared
    /// once is_loading_history() returns false.
    session_pending_auto_scroll: bool,
    /// Cached project path for the ProjectManage dialog (captured at open time
    /// so the dialog stays valid even if the project list changes underneath).
    project_manage_path: Option<String>,
    /// Transient alert shown on ProjectSelector when path validation fails.
    /// (message, timestamp) — auto-dismissed after PATH_ERROR_ALERT_SECS.
    path_error_alert: Option<(String, Instant)>,
    /// When Some, the model should be restored for the current project after
    /// the RPC handshake completes.  Set after `connect_by_cwd`; cleared once
    /// the saved model is applied via `set_model`.
    pending_model_restore: Option<crate::session::Model>,

    /// When true, SessionView was opened from SessionsView (the full session
    /// list) and B should return there instead of Dashboard.
    session_view_from_sessions_list: bool,
    /// Saved cursor position in SessionsView before opening a session,
    /// restored when returning from SessionView.
    sessions_list_saved_cursor: usize,
    /// Whether we have synced discovered project dirs from the dispatcher
    /// (one-shot on first ProjectSelector draw).
    dirs_synced: bool,
    /// Status images for SessionView header (loaded on first frame).
    status_images: Option<StatusImages>,
    /// Which header zone is focused in SessionView (0=model, 1=thinking, 2=none).
    /// Tab cycles through interactive zones. Default is "none" — no cell is
    /// pre-highlighted when entering SessionView.
    session_header_focus: usize,
    /// When Some, Mode::KeyboardInput is editing a dictated message
    /// (NewSession / FollowUp) instead of a project path. Entered via the
    /// InputActions menu → "Edit"; the VoiceInput widget (with its STT
    /// engine) is stashed in `osk_stashed_voice_input` while the OSK owns
    /// the text, and restored on cancel.
    osk_edit_target: Option<InputMenuTarget>,
    /// VoiceInput stashed while the on-screen keyboard edits its text.
    osk_stashed_voice_input: Option<VoiceInput>,
    /// State of the fullscreen answer selector (PI questions).
    /// `Some` whenever Mode::AnswerSelector is active.
    answer: Option<AnswerState>,
}

impl App {
    pub fn new() -> Self {
        let project_manager = ProjectManager::new();
        let rpc = PiRpcClient::new();
        // Initialize debug log file for Anbernic troubleshooting
        Self::init_debug_log();
        // Multi-harness: the user picks a project from the selector, which
        // reattaches to / spawns a persistent harness for that cwd. We do NOT
        // auto-connect to a default relay on startup.
        Self {
            born: Instant::now(),
            mode: Mode::ProjectSelector,
            dashboard: Dashboard::new(),
            rpc,
            new_session_input: None,
            text_input_buffer: None,
            text_input: None,
            text_followup_buffer: None,
            text_edit_needs_focus: false,
            draft: None,
            followup_draft: None,
            provider_selector: ProviderSelector::new(),
            cached_providers: Vec::new(),
            selected_provider: None,
            provider_selector_from_session: false,
            model_selector: ModelSelector::new(),
            sessions_list: CursorList::new(),
            dialog: Dialog::None,
            project_manager,
            osk_state: OskState::new(),
            project_selector_cursor: 0,
            path_draft: None,
            harness_running: HashMap::new(),
            harness_running_at: None,
            dispatcher_alive: true,
            session_scroll_offset: 0.0,
            session_page_step: 100.0, // updated each frame in draw_session_view
            session_auto_scroll_bottom: false,
            session_pending_auto_scroll: false,
            project_manage_path: None,
            path_error_alert: None,
            pending_model_restore: None,

            session_view_from_sessions_list: false,
            sessions_list_saved_cursor: 0,
            dirs_synced: false,
            status_images: None,
            session_header_focus: SESSION_HEADER_FOCUS_NONE,
            osk_edit_target: None,
            osk_stashed_voice_input: None,
            answer: None,
        }
    }

    /// Check if warmup period has elapsed (ignore keys during warmup).
    fn warmed_up(&self) -> bool {
        self.born.elapsed().as_secs_f32() >= WARMUP_SECS
    }

    /// Initialize debug log file for Anbernic troubleshooting.
    /// Writes to /tmp/pilink_debug.log on the device.
    fn init_debug_log() {
        let log_path = "/tmp/pilink_debug.log";
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
            let _ = writeln!(
                f,
                "\n=== PI Link started at {} ===",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
        }
    }

    /// Append a message to the debug log file.
    fn debug_log(msg: &str) {
        let log_path = "/tmp/pilink_debug.log";
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
            let _ = writeln!(
                f,
                "[{}] {}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
                msg
            );
        }
    }

    /// Transition into SessionView with the header focus reset to "none"
    /// (no cell pre-highlighted). All entry points into SessionView go
    /// through here so the default is always no-focus, not the model cell.
    fn enter_session_view(&mut self) {
        Self::debug_log(&format!(
            "enter_session_view: state={:?} loading_history={}",
            self.rpc.state(),
            self.rpc.is_loading_history()
        ));
        self.session_header_focus = SESSION_HEADER_FOCUS_NONE;
        self.mode = Mode::SessionView;
        // A PI question may have arrived while we were away (e.g. the user
        // navigated to ProjectSelector while the agent was asking) — open
        // the AnswerSelector as soon as we are back in session context.
        self.maybe_open_answer_selector();
    }

    /// Modes in which a pending PI question may steal focus immediately.
    fn answer_selector_can_open(&self) -> bool {
        matches!(
            self.mode,
            Mode::SessionView
                | Mode::TextInput
                | Mode::Dashboard
                | Mode::NewSession
                | Mode::SessionsView
        )
    }

    /// If PI is waiting on a dialog (extension_ui_request, e.g. the
    /// ask_user_question tool), open or refresh the AnswerSelector mode.
    /// Called from update() every frame and from enter_session_view().
    fn maybe_open_answer_selector(&mut self) {
        if !self.rpc.pending_dialog().is_some() {
            return;
        }
        if matches!(self.mode, Mode::AnswerSelector) {
            // Refresh in place: take the new dialog and replace the state
            // (follow-up `input` after the sentinel row, or the next question
            // of a multi-question form).
            if let Some(dialog) = self.rpc.take_pending_dialog() {
                if let Some(ref mut st) = self.answer {
                    let method = dialog.method.clone();
                    st.replace_dialog(dialog);
                    if matches!(method, DialogMethod::Input | DialogMethod::Editor) {
                        st.enter_custom();
                    }
                }
            }
            return;
        }
        if self.answer_selector_can_open() {
            if let Some(dialog) = self.rpc.take_pending_dialog() {
                Self::debug_log(&format!(
                    "opening AnswerSelector: method={:?} title={:?}",
                    dialog.method, dialog.title
                ));
                self.answer = Some(AnswerState::new(dialog));
                self.mode = Mode::AnswerSelector;
            }
        }
        // Otherwise (ProjectSelector / KeyboardInput) the dialog stays
        // pending in the rpc client; enter_session_view() will pick it up.
    }

    /// Finish the answer flow with a raw option/value string (select option,
    /// sentinel row, input/editor value). Sends extension_ui_response and
    /// returns to SessionView.
    fn answer_finish_value(&mut self, value: String) {
        let id = self
            .answer
            .as_ref()
            .map(|st| st.dialog.id.clone())
            .unwrap_or_default();
        if id.is_empty() {
            eprintln!("[PI Link] answer_finish_value: no dialog id — dropped");
        } else {
            self.rpc.send_ui_response_value(&id, &value);
        }
        self.answer_cleanup();
    }

    /// Finish a confirm dialog.
    fn answer_finish_confirmed(&mut self, confirmed: bool) {
        let id = self
            .answer
            .as_ref()
            .map(|st| st.dialog.id.clone())
            .unwrap_or_default();
        if id.is_empty() {
            eprintln!("[PI Link] answer_finish_confirmed: no dialog id — dropped");
        } else {
            self.rpc.send_ui_response_confirmed(&id, confirmed);
        }
        self.answer_cleanup();
    }

    /// Tear down the AnswerSelector state and return to SessionView.
    fn answer_cleanup(&mut self) {
        if let Some(ref mut st) = self.answer {
            st.shutdown_voice();
        }
        self.answer = None;
        self.osk_edit_target = None;
        self.osk_state.clear();
        self.session_scroll_offset = 0.0;
        self.session_auto_scroll_bottom = true;
        self.enter_session_view();
    }

    /// After `connect_by_cwd`, look up the saved model for the current project
    /// and schedule it for restoration once the RPC handshake completes.
    fn schedule_model_restore(&mut self) {
        if let Some(path) = self.project_manager.current_project_path() {
            if let Some((provider, model_id)) = self.project_manager.model_for_project(path) {
                self.pending_model_restore = Some(crate::session::Model::new(&provider, &model_id));
            }
        }
    }

    fn is_in_dialog(&self) -> bool {
        !matches!(self.dialog, Dialog::None)
    }

    // ── key dispatch ────────────────────────────────────────────────────

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if !self.warmed_up() {
            return;
        }
        if self.is_in_dialog() {
            return;
        } // dialogs handled separately

        let mut toggle = false;
        let mut up = false;
        let mut down = false;
        let mut left = false;
        let mut right = false;
        let mut clear = false;
        let mut submit = false;
        let mut back = false;
        let mut page_up = false;
        let mut page_down = false;
        let mut tab = false;

        // PageUp / PageDown are the canonical page-navigation keys; on
        // Mac we also accept Q / Z as aliases (Q=pageUp, Z=pageDown) so the
        // on-screen hint bar's `[Q]`/`[Z]` labels match real behaviour.
        // On Anbernic the device's gptokeyb maps the shoulder buttons
        // L1/R1 → PageDown and L2/R2 → PageUp (top shoulder = pgDn, trigger =
        // pgUp on both sides — lefty/righty equivalents; see anbernic_setup.md
        // §9.4). In SessionView the d-pad ←/→ also page (Anbernic only).
        //
        // `submit` (X) is still used by the on-screen keyboard (KeyboardInput
        // mode) to confirm a path. On the NewSession / TextInput screens it is
        // deliberately ignored: Send lives behind the Menu (Tab on Mac, Y on
        // Anbernic) so X is free for typing on Mac. `clear` (Y / Backspace) is
        // read because Anbernic uses Y to open the Menu and ProjectSelector
        // uses Y for its Manage menu; on the Mac input screens `clear` is
        // simply ignored so Backspace edits text normally.
        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = ev
                {
                    match key {
                        egui::Key::Enter | egui::Key::Space => toggle = true,
                        egui::Key::Escape => back = true,
                        egui::Key::ArrowUp => up = true,
                        egui::Key::ArrowDown => down = true,
                        egui::Key::ArrowLeft => left = true,
                        egui::Key::ArrowRight => right = true,
                        egui::Key::Backspace | egui::Key::Y => clear = true,
                        egui::Key::X => submit = true,
                        egui::Key::PageUp | egui::Key::Q => page_up = true,
                        egui::Key::PageDown | egui::Key::Z => page_down = true,
                        egui::Key::Tab => tab = true,
                        _ => {}
                    }
                }
            }
        });

        // Remap for the new dashboard paradigm:
        // A (Enter/Space) = primary action
        // B (Esc) = back / exit
        // Y (Backspace) = clear / secondary  (Anbernic: also opens input Menu)
        // X             = submit (keyboard path confirm) — NOT direct send on input screens
        // Tab           = Mac input Menu / dashboard focus cycle

        match &self.mode {
            Mode::Dashboard => {
                let history_count = self.rpc.session_history().len();

                // Focus cycling:
                //   Mac      : Tab → cycle forward (unchanged)
                //   Anbernic : → = cycle forward, ← = cycle backward
                match crate::platform::current() {
                    crate::platform::Platform::Mac => {
                        if tab {
                            self.dashboard.cycle_focus(history_count);
                        }
                    }
                    crate::platform::Platform::Anbernic => {
                        if right {
                            self.dashboard.cycle_focus(history_count);
                        }
                        if left {
                            self.dashboard.cycle_focus_backward(history_count);
                        }
                        // Y (Backspace) — same purpose as ←/→: cycle focus.
                        if clear {
                            self.dashboard.cycle_focus(history_count);
                        }
                    }
                }

                // Up/Down navigate within sessions (Anbernic) or with boundary crossing (Mac)
                if up {
                    self.dashboard.focus_up(history_count);
                }
                if down {
                    self.dashboard.focus_down(history_count);
                }

                if toggle {
                    match self.dashboard.focused_section() {
                        DashboardSection::ModelName => {
                            // Step 1: open provider selector
                            self.cached_providers =
                                ProviderSelector::extract_providers(self.rpc.available_models());
                            self.provider_selector.sync_with_current(
                                &self.cached_providers,
                                self.rpc.current_model(),
                            );
                            self.provider_selector_from_session = false;
                            self.mode = Mode::ProviderSelector;
                        }
                        DashboardSection::Sessions => {
                            let cursor = self.dashboard.session_cursor();
                            let visible_sessions =
                                history_count.min(crate::dashboard::DASHBOARD_MAX_SESSIONS);
                            let has_all_sessions =
                                history_count > crate::dashboard::DASHBOARD_MAX_SESSIONS;

                            if cursor < visible_sessions {
                                // Open the selected session
                                if let Some(entry) = self.rpc.session_history().get(cursor) {
                                    let file_path = entry.file.clone();
                                    let cost = entry.total_cost;
                                    let last_tokens = entry.last_tokens;
                                    Self::debug_log(&format!("Dashboard: opening session file='{}' cursor={} loading_history={} state={:?}", 
                                        file_path, cursor, self.rpc.is_loading_history(), self.rpc.state()));
                                    self.rpc.load_session_messages(&file_path);
                                    self.rpc.set_displayed_cost(cost, last_tokens);
                                    self.session_scroll_offset = 0.0;
                                    self.session_pending_auto_scroll = true;
                                    self.enter_session_view();
                                }
                            } else if has_all_sessions && cursor == visible_sessions {
                                // "All Sessions (NN)" → SessionsView
                                self.sessions_list
                                    .set_cursor(0, self.rpc.session_history().len());
                                self.mode = Mode::SessionsView;
                            } else {
                                // "+New Session"
                                let text = self.draft.take().unwrap_or_default();
                                self.new_session_input = Some(VoiceInput::new_with_text(&text));
                                self.text_input_buffer = Some(text);
                                self.text_edit_needs_focus = true;
                                self.mode = Mode::NewSession;
                            }
                        }
                        DashboardSection::NewSession => {
                            // Anbernic: dedicated focus stop for "+New Session"
                            let text = self.draft.take().unwrap_or_default();
                            self.new_session_input = Some(VoiceInput::new_with_text(&text));
                            self.text_input_buffer = Some(text);
                            self.text_edit_needs_focus = true;
                            self.mode = Mode::NewSession;
                        }
                    }
                }
                if back {
                    // B from dashboard = return to project selector
                    eprintln!("[PI Link] dashboard → project selector");
                    self.osk_state.clear();
                    self.project_selector_cursor = 0;
                    self.mode = Mode::ProjectSelector;
                }
            }
            Mode::ProviderSelector => {
                let n = self.cached_providers.len();
                if up {
                    self.provider_selector.focus_up(n);
                }
                if down {
                    self.provider_selector.focus_down(n);
                }
                if page_up {
                    self.provider_selector.page_up(n);
                }
                if page_down {
                    self.provider_selector.page_down(n);
                }
                if toggle {
                    if let Some(provider) = self
                        .provider_selector
                        .cursor_provider(&self.cached_providers)
                        .map(|s| s.to_string())
                    {
                        self.selected_provider = Some(provider.clone());
                        // Build filtered model list for this provider
                        let filtered: Vec<Model> = self
                            .rpc
                            .available_models()
                            .iter()
                            .filter(|m| m.provider == provider)
                            .cloned()
                            .collect();
                        // Sync model selector cursor with current model if it belongs to this provider
                        self.model_selector
                            .sync_with_current(&filtered, self.rpc.current_model());
                        self.mode = Mode::ModelSelector;
                    }
                }
                if back {
                    // Return to the screen we came from
                    if self.provider_selector_from_session {
                        self.provider_selector_from_session = false;
                        self.enter_session_view();
                    } else {
                        self.mode = Mode::Dashboard;
                    }
                }
            }
            Mode::ModelSelector => {
                // Work with filtered models (only from selected provider)
                let filtered: Vec<Model> = self
                    .rpc
                    .available_models()
                    .iter()
                    .filter(|m| Some(&m.provider) == self.selected_provider.as_ref())
                    .cloned()
                    .collect();
                let n = filtered.len();
                if up {
                    self.model_selector.focus_up(n);
                }
                if down {
                    self.model_selector.focus_down(n);
                }
                if page_up {
                    self.model_selector.page_up(n);
                }
                if page_down {
                    self.model_selector.page_down(n);
                }
                if toggle {
                    if let Some(m) = self.model_selector.cursor_model(&filtered).cloned() {
                        self.rpc.set_model(m.clone());
                        // Save as per-project default model
                        if let Some(path) = self
                            .project_manager
                            .current_project_path()
                            .map(|s| s.to_string())
                        {
                            self.project_manager.set_model_for_project(
                                &path,
                                &m.provider,
                                &m.model,
                            );
                        }
                    }
                    // Return to the screen we came from
                    if self.provider_selector_from_session {
                        self.provider_selector_from_session = false;
                        self.enter_session_view();
                    } else {
                        self.mode = Mode::Dashboard;
                    }
                }
                if back {
                    // B from model selector → go back to provider selector
                    self.mode = Mode::ProviderSelector;
                }
            }
            Mode::SessionsView => {
                let n = self.rpc.session_history().len();
                if up {
                    self.sessions_list.focus_up(n);
                }
                if down {
                    self.sessions_list.focus_down(n);
                }
                if page_up {
                    self.sessions_list.page_up(n);
                }
                if page_down {
                    self.sessions_list.page_down(n);
                }
                if toggle {
                    // Open the selected session
                    if let Some(entry) = self.rpc.session_history().get(self.sessions_list.cursor())
                    {
                        let file_path = entry.file.clone();
                        let cost = entry.total_cost;
                        let last_tokens = entry.last_tokens;
                        self.rpc.load_session_messages(&file_path);
                        self.rpc.set_displayed_cost(cost, last_tokens);
                        self.session_scroll_offset = 0.0;
                        self.session_pending_auto_scroll = true;
                        self.session_view_from_sessions_list = true;
                        self.sessions_list_saved_cursor = self.sessions_list.cursor();
                        self.enter_session_view();
                    }
                }
                if back {
                    self.session_view_from_sessions_list = false;
                    self.mode = Mode::Dashboard;
                }
            }
            Mode::SessionView => {
                // Scroll by keyboard: ↑/↓ = one row, PageUp/PageDown (Q/Z) = one screen.
                // LINE_STEP ≈ one row of message body text; PAGE_STEP is updated in
                // draw_session_view to match the messages area height.
                const LINE_STEP: f32 = 18.0;

                // Thinking menu takes priority over normal keys
                if up {
                    self.session_scroll_offset = (self.session_scroll_offset - LINE_STEP).max(0.0);
                    self.session_auto_scroll_bottom = false;
                }
                if down {
                    self.session_scroll_offset += LINE_STEP;
                }
                if page_up {
                    self.session_scroll_offset =
                        (self.session_scroll_offset - self.session_page_step).max(0.0);
                    self.session_auto_scroll_bottom = false;
                }
                if page_down {
                    self.session_scroll_offset += self.session_page_step;
                }
                // Anbernic only: d-pad ←/→ page through the session (in
                // addition to the shoulder buttons L2/R2 = pgUp, L1/R1 = pgDn).
                // Mac is unchanged — ←/→ do nothing here.
                if (left || right)
                    && crate::platform::current() == crate::platform::Platform::Anbernic
                {
                    if left {
                        self.session_scroll_offset = (self.session_scroll_offset
                            - self.session_page_step)
                            .max(0.0);
                        self.session_auto_scroll_bottom = false;
                    }
                    if right {
                        self.session_scroll_offset += self.session_page_step;
                    }
                }
                // Focus cycling through interactive header zones:
                //   Mac      : Tab → cycle forward (unchanged)
                //   Anbernic : Y (Backspace) = cycle forward — ←/→ are
                //              reserved for session paging now
                match crate::platform::current() {
                    crate::platform::Platform::Mac => {
                        if tab {
                            self.session_header_focus =
                                (self.session_header_focus + 1) % SESSION_HEADER_FOCUS_COUNT;
                        }
                    }
                    crate::platform::Platform::Anbernic => {
                        if clear {
                            self.session_header_focus =
                                (self.session_header_focus + 1) % SESSION_HEADER_FOCUS_COUNT;
                        }
                    }
                }
                if toggle {
                    // A on focused zone → zone-specific action
                    match self.session_header_focus {
                        0 => {
                            // Model name focused → open ProviderSelector (step 1)
                            self.cached_providers =
                                ProviderSelector::extract_providers(self.rpc.available_models());
                            self.provider_selector.sync_with_current(
                                &self.cached_providers,
                                self.rpc.current_model(),
                            );
                            self.provider_selector_from_session = true;
                            self.mode = Mode::ProviderSelector;
                        }
                        1 => {
                            // Thinking indicator focused → cycle thinking level
                            self.rpc.cycle_thinking_level();
                        }
                        _ => {
                            // No focus → open text/voice input for follow-up
                            let draft_text = self.followup_draft.take().unwrap_or_default();
                            self.text_input = Some(VoiceInput::new_with_text(&draft_text));
                            self.text_followup_buffer = Some(draft_text);
                            self.text_edit_needs_focus = true;
                            self.mode = Mode::TextInput;
                        }
                    }
                }
                if back {
                    if self.session_header_focus != SESSION_HEADER_FOCUS_NONE {
                        // B clears focus to "none" first
                        self.session_header_focus = SESSION_HEADER_FOCUS_NONE;
                    } else if self.session_view_from_sessions_list {
                        // Return to the session list we came from, restoring cursor
                        self.session_view_from_sessions_list = false;
                        self.sessions_list.set_cursor(
                            self.sessions_list_saved_cursor,
                            self.rpc.session_history().len(),
                        );
                        self.mode = Mode::SessionsView;
                    } else {
                        self.mode = Mode::Dashboard;
                    }
                }
            }
            Mode::NewSession => {
                // Compute voice usability BEFORE taking mutable borrow
                let voice_ok = self.voice_is_usable();

                // Update engine first (immutable borrows are fine)
                if let Some(ref mut vi) = self.new_session_input {
                    vi.update_engine();
                    if toggle && voice_ok {
                        vi.toggle();
                    }
                }

                // Open the input actions menu (Clear / Send):
                //   Mac      → Tab   (Y / Backspace must stay free for typing)
                //   Anbernic → Y
                let menu_open = match crate::platform::current() {
                    crate::platform::Platform::Mac => tab,
                    crate::platform::Platform::Anbernic => clear,
                };
                if menu_open {
                    // Opening the menu while recording (STT Listening) must stop the
                    // recording first, so the mic doesn't keep capturing menu-
                    // navigation noise; the user later re-arms recording with A.
                    if let Some(ref mut vi) = self.new_session_input {
                        vi.stop();
                    }
                    self.dialog = Dialog::InputActions {
                        menu: context_menu::ContextMenu::new(),
                        target: InputMenuTarget::NewSession,
                    };
                } else if back {
                    // Auto-save as draft if text exists, then exit
                    let current_text = self.current_input_text();
                    if !current_text.is_empty() {
                        self.draft = Some(current_text);
                    }
                    if let Some(mut vi) = self.new_session_input.take() {
                        vi.kill_server();
                    }
                    self.text_input_buffer = None;
                    self.text_edit_needs_focus = false;
                    self.mode = Mode::Dashboard;
                }
            }
            Mode::ProjectSelector => {
                // List = recent projects + [+]. Clone to an owned Vec so the
                // immutable borrow of project_manager ends before we mutate it
                // (select_project) below.
                let projects = self.project_manager.recent_projects().to_vec();
                let total = projects.len() + 1; // last item is always [+]
                let cursor = self.project_selector_cursor;

                // ↑ = move cursor up (wrap)
                if up && total > 1 {
                    self.project_selector_cursor = if cursor == 0 { total - 1 } else { cursor - 1 };
                }
                // ↓ = move cursor down (wrap)
                if down && total > 1 {
                    self.project_selector_cursor = (cursor + 1) % total;
                }

                // A = action
                if toggle {
                    let c = self.project_selector_cursor;
                    if c < projects.len() {
                        // Select an existing project → reattach to / spawn a
                        // warm harness for that cwd, then go to the Dashboard.
                        let new_path = projects[c].clone();
                        self.rpc.connect_by_cwd(&new_path);
                        self.project_manager.select_project(&new_path);
                        self.schedule_model_restore();
                        self.mode = Mode::Dashboard;
                    } else {
                        // [+] → open keyboard input screen
                        self.osk_state.clear();
                        self.path_error_alert = None; // clear stale alert
                                                      // Restore draft if exists.
                        if let Some(draft) = self.path_draft.take() {
                            self.osk_state.text.push_str(&draft);
                        }
                        self.mode = Mode::KeyboardInput;
                    }
                }

                // Y = open context menu for the focused project (if not [+]).
                if clear {
                    let c = self.project_selector_cursor;
                    if c < projects.len() {
                        let path = projects[c].clone();
                        let running = self
                            .harness_running
                            .get(path.as_str())
                            .copied()
                            .unwrap_or(false);
                        // Start cursor on first enabled item (skip Stop if harness not running)
                        let initial_cursor = if running { 0 } else { 1 };
                        self.project_manage_path = Some(path);
                        self.dialog = Dialog::ProjectManage {
                            project_index: c,
                            menu: context_menu::ContextMenu::with_cursor(initial_cursor),
                        };
                    }
                }

                // Open global Settings menu (stop-on-exit, theme, host IP).
                //   Mac      : Tab  (unchanged)
                //   Anbernic : X    (submit key)
                let settings_open = match crate::platform::current() {
                    crate::platform::Platform::Mac => tab,
                    crate::platform::Platform::Anbernic => submit,
                };
                if settings_open {
                    // Start cursor on the first enabled item.
                    self.dialog = Dialog::Settings {
                        menu: context_menu::ContextMenu::with_cursor(0),
                    };
                }

                // B = exit (only makes sense if a default project is set).
                // Harnesses are NEVER stopped on exit: sessions run on the Mac
                // (persistent dispatcher) and are independent of this client —
                // they keep working after the app (or the handheld) is gone.
                // A specific harness can still be stopped explicitly via
                // ProjectSelector → Y → Manage → Stop harness.
                if back && self.project_manager.current_project_path().is_some() {
                    eprintln!(
                        "[PI Link] exit from project selector (harnesses keep running)"
                    );
                    kill_stt_server();
                    std::process::exit(0);
                }
            }
            Mode::KeyboardInput => {
                let current_time = ctx.input(|i| i.time);
                let editing = self.osk_state.is_editing();

                // ── Toggle: keyboard mode ↔ edit mode ─────────────────────
                //   Mac      : Tab  (unchanged)
                //   Anbernic : R1   (PageDown key)
                let edit_toggle = match crate::platform::current() {
                    crate::platform::Platform::Mac => tab,
                    crate::platform::Platform::Anbernic => page_down,
                };
                if edit_toggle {
                    self.osk_state.toggle_mode();
                    self.osk_state.cancel_a_press();
                    self.osk_state.clear_held();
                    return; // early exit — skip rest of key processing this frame
                }

                if editing {
                    // ── INPUT EDIT MODE: cursor in text ────────────────────
                    // Direction keys: hold-repeat for fast navigation in text.
                    let mut any_dir = false;
                    ctx.input(|i| {
                        if i.key_down(egui::Key::ArrowLeft) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowRight) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowUp) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowDown) {
                            any_dir = true;
                        }
                    });
                    if any_dir {
                        let initial = 0.35_f64;
                        let period = 0.05_f64;
                        ctx.input(|i| {
                            // Fire moves every event (egui provides key repeat events).
                            for ev in i.events.iter() {
                                if let egui::Event::Key {
                                    key, pressed: true, ..
                                } = ev
                                {
                                    // Throttle: if key is newly pressed move immediately;
                                    // if it's a repeat move only if enough time passed.
                                    let ok_move = true; // repeat events already throttled
                                    if ok_move {
                                        match key {
                                            egui::Key::ArrowLeft => {
                                                self.osk_state.move_cursor_left()
                                            }
                                            egui::Key::ArrowRight => {
                                                self.osk_state.move_cursor_right()
                                            }
                                            egui::Key::ArrowUp => self.osk_state.move_cursor_up(),
                                            egui::Key::ArrowDown => {
                                                self.osk_state.move_cursor_down()
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            // Also poll key_down for the frame this key is newly pressed
                            // (egui events may lag; poll-based catch-up).
                            let _ = (initial, period);
                        });
                    }

                    // A key: long-press → uppercase insert.
                    ctx.input(|i| {
                        for ev in i.events.iter() {
                            if let egui::Event::Key {
                                key,
                                pressed,
                                repeat: false,
                                ..
                            } = ev
                            {
                                let is_a = *key == egui::Key::Enter || *key == egui::Key::Space;
                                if is_a {
                                    if *pressed {
                                        self.osk_state.on_a_press(current_time);
                                    } else if self.osk_state.a_is_active() {
                                        self.osk_state.on_a_release(current_time);
                                    }
                                }
                            }
                        }
                    });

                    // Y = delete char before cursor
                    if clear {
                        self.osk_state.delete_before_cursor();
                    }

                    // X = open context menu. In message-editing mode the
                    // target is the screen we came from (Send uses the OSK
                    // text); otherwise it's the path keyboard.
                    if submit {
                        self.dialog = Dialog::InputActions {
                            menu: context_menu::ContextMenu::new(),
                            target: self.osk_edit_target.unwrap_or(InputMenuTarget::KeyboardPath),
                        };
                    }

                    // B = leave the keyboard screen.
                    //   message-editing → back to the voice input screen
                    //   path mode       → save draft, ProjectSelector
                    if back {
                        self.osk_state.cancel_a_press();
                        if self.osk_edit_target.is_some() {
                            self.cancel_osk_edit();
                        } else if !self.osk_state.text().is_empty() {
                            self.path_draft = Some(self.osk_state.text().to_string());
                            self.mode = Mode::ProjectSelector;
                        } else {
                            self.mode = Mode::ProjectSelector;
                        }
                    }
                } else {
                    // ── KEYBOARD MODE: default ─────────────────────────────
                    // Hold-repeat for grid cursor movement.
                    let mut any_dir = false;
                    ctx.input(|i| {
                        if i.key_down(egui::Key::ArrowLeft) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowRight) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowUp) {
                            any_dir = true;
                        }
                        if i.key_down(egui::Key::ArrowDown) {
                            any_dir = true;
                        }
                    });
                    if any_dir {
                        ctx.input(|i| {
                            if i.key_down(egui::Key::ArrowLeft) {
                                self.osk_state.tick_left(current_time);
                            }
                            if i.key_down(egui::Key::ArrowRight) {
                                self.osk_state.tick_right(current_time);
                            }
                            if i.key_down(egui::Key::ArrowUp) {
                                self.osk_state.tick_up(current_time);
                            }
                            if i.key_down(egui::Key::ArrowDown) {
                                self.osk_state.tick_down(current_time);
                            }
                        });
                    } else {
                        self.osk_state.clear_held();
                    }

                    // A key: long-press = capital, short = lowercase.
                    ctx.input(|i| {
                        for ev in i.events.iter() {
                            if let egui::Event::Key {
                                key,
                                pressed,
                                repeat: false,
                                ..
                            } = ev
                            {
                                let is_a = *key == egui::Key::Enter || *key == egui::Key::Space;
                                if is_a {
                                    if *pressed {
                                        self.osk_state.on_a_press(current_time);
                                    } else if self.osk_state.a_is_active() {
                                        self.osk_state.on_a_release(current_time);
                                    }
                                }
                            }
                        }
                    });

                    // Y = backspace
                    if clear {
                        self.osk_state.backspace();
                    }

                    // X = open context menu — same target logic as edit mode
                    // above (message-editing vs path keyboard).
                    if submit {
                        self.dialog = Dialog::InputActions {
                            menu: context_menu::ContextMenu::new(),
                            target: self.osk_edit_target.unwrap_or(InputMenuTarget::KeyboardPath),
                        };
                    }

                    // B = leave the keyboard screen (see edit-mode branch).
                    if back {
                        self.osk_state.cancel_a_press();
                        if self.osk_edit_target.is_some() {
                            self.cancel_osk_edit();
                        } else if !self.osk_state.text().is_empty() {
                            self.path_draft = Some(self.osk_state.text().to_string());
                            self.mode = Mode::ProjectSelector;
                        } else {
                            self.mode = Mode::ProjectSelector;
                        }
                    }
                }
            }
            Mode::TextInput => {
                // Voice usability check
                let voice_ok = self.voice_is_usable_text_input();

                // Update STT engine
                if let Some(ref mut vi) = self.text_input {
                    vi.update_engine();
                    if toggle && voice_ok {
                        vi.toggle();
                    }
                }

                // Open the input actions menu (Clear / Send):
                //   Mac      → Tab   (Y / Backspace must stay free for typing)
                //   Anbernic → Y
                let menu_open = match crate::platform::current() {
                    crate::platform::Platform::Mac => tab,
                    crate::platform::Platform::Anbernic => clear,
                };
                if menu_open {
                    // Same guard as NewSession: opening the menu with the
                    // host running stops the recording (otherwise the
                    // mic keeps capturing through menu navigation).
                    if let Some(ref mut vi) = self.text_input {
                        vi.stop();
                    }
                    self.dialog = Dialog::InputActions {
                        menu: context_menu::ContextMenu::new(),
                        target: InputMenuTarget::FollowUp,
                    };
                } else if back {
                    // B = back to SessionView (auto-save draft if text exists)
                    let current_text = self.current_text_input_text();
                    if !current_text.is_empty() {
                        // Auto-save as draft silently
                        self.followup_draft = Some(current_text);
                    }
                    if let Some(mut vi) = self.text_input.take() {
                        vi.kill_server();
                    }
                    self.text_followup_buffer = None;
                    self.text_edit_needs_focus = false;
                    self.enter_session_view();
                }
            }
            Mode::AnswerSelector => {
                let Some(ref mut st) = self.answer else {
                    // State lost (shouldn't happen) — recover to SessionView.
                    self.enter_session_view();
                    return;
                };

                // ── Warning overlay («нельзя выйти без ответа», Task 06) ──
                // Any key closes the warning. B while the warning is open
                // cancels the dialog entirely (extension receives undefined
                // / false) — the escape hatch if the agent is stuck.
                if st.must_answer_warning {
                    if back {
                        let id = st.dialog.id.clone();
                        self.rpc.send_ui_response_cancelled(&id);
                        self.answer_cleanup();
                    } else if toggle || clear {
                        if let Some(ref mut st) = self.answer {
                            st.must_answer_warning = false;
                        }
                    }
                    return;
                }

                match st.phase {
                    AnswerPhase::List => {
                        let is_confirm = st.dialog.method == DialogMethod::Confirm;
                        if up && !st.rows.is_empty() {
                            st.cursor = if st.cursor == 0 {
                                st.rows.len() - 1
                            } else {
                                st.cursor - 1
                            };
                        }
                        if down && !st.rows.is_empty() {
                            st.cursor = (st.cursor + 1) % st.rows.len();
                        }
                        if toggle {
                            if let Some(row) = st.selected_row().cloned() {
                                if is_confirm {
                                    self.answer_finish_confirmed(row.raw == "yes");
                                } else if row.is_custom {
                                    // Sentinel row: answer the select with the
                                    // raw sentinel string; the extension then
                                    // sends a follow-up `input` dialog which
                                    // replaces the dialog in place.
                                    let id = self
                                        .answer
                                        .as_ref()
                                        .map(|s| s.dialog.id.clone())
                                        .unwrap_or_default();
                                    self.rpc.send_ui_response_value(&id, &row.raw);
                                    if let Some(ref mut s) = self.answer {
                                        s.enter_custom();
                                    }
                                } else {
                                    self.answer_finish_value(row.raw);
                                }
                            }
                        }
                        if back {
                            if is_confirm {
                                // B on a yes/no question = No (that IS an answer).
                                self.answer_finish_confirmed(false);
                            } else if let Some(ref mut s) = self.answer {
                                s.must_answer_warning = true;
                            }
                        }
                    }
                    AnswerPhase::Custom => {
                        // Voice input (Anbernic) / text field (Mac).
                        let voice_ok = st.voice_input.is_some()
                            && st
                                .voice_input
                                .as_ref()
                                .map(|vi| !matches!(vi.phase(), SttPhase::Failed(_)))
                                .unwrap_or(false);
                        if let Some(ref mut vi) = st.voice_input {
                            vi.update_engine();
                            if toggle && voice_ok {
                                vi.toggle();
                            }
                        }

                        // Open the input actions menu (Send / Clear / Edit):
                        //   Mac      → Tab
                        //   Anbernic → Y
                        let menu_open = match crate::platform::current() {
                            crate::platform::Platform::Mac => tab,
                            crate::platform::Platform::Anbernic => clear,
                        };
                        if menu_open {
                            if let Some(ref mut vi) = st.voice_input {
                                vi.stop();
                            }
                            self.dialog = Dialog::InputActions {
                                menu: context_menu::ContextMenu::new(),
                                target: InputMenuTarget::Answer,
                            };
                        }

                        if back {
                            if let Some(ref mut s) = self.answer {
                                s.must_answer_warning = true;
                            }
                        }
                    }
                }
            }
        }
    }

    fn handle_dialog_keys(&mut self, ctx: &egui::Context) {
        if !self.is_in_dialog() {
            return;
        }

        // Context menus own their cursor state and read keys via ctx.input() inside show().
        // Don't consume the dialog state here — let draw_dialog do it.
        if matches!(
            self.dialog,
            Dialog::ProjectManage { .. }
                | Dialog::SendAsSteerOrFollowUp { .. }
                | Dialog::InputActions { .. }
                | Dialog::Settings { .. }
        ) {
            return;
        }

        let mut yes = false; // A = confirm
        let mut no = false; // B = cancel
        let mut up = false;
        let mut down = false;

        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = ev
                {
                    match key {
                        egui::Key::Enter | egui::Key::Space => yes = true,
                        egui::Key::Escape => no = true,
                        egui::Key::ArrowUp => up = true,
                        egui::Key::ArrowDown => down = true,
                        _ => {}
                    }
                }
            }
        });

        // BUGFIX: Only close dialog if user actually pressed yes or no.
        // Previously mem::replace ran every frame, closing the dialog
        // on the very first frame even without any key press — the dialog
        // would flash for one frame and disappear with no action taken.
        if !yes && !no {
            return; // keep dialog open, wait for user input
        }
        match std::mem::replace(&mut self.dialog, Dialog::None) {
            Dialog::ClearConfirm { target } => {
                if yes {
                    match target {
                        ClearTarget::NewSessionInput => {
                            if let Some(ref mut vi) = self.new_session_input {
                                vi.clear_all();
                            }
                            if let Some(ref mut tb) = self.text_input_buffer {
                                tb.clear();
                            }
                        }
                    }
                    // Dialog cleared, continue
                }
                if no {
                    // Just close dialog, no action
                }
            }

            Dialog::ProjectManage { .. }
            | Dialog::SendAsSteerOrFollowUp { .. }
            | Dialog::InputActions { .. }
            | Dialog::Settings { .. } => {
                // Unreachable — early return above prevents context menus from entering mem::replace.
            }
            Dialog::None => {}
        }
    }

    /// Returns true if STT is ready/usable. False if Failed.
    ///
    /// On Mac, STT is never available (returns false immediately).
    /// On Anbernic the STT model takes ~40 s to load — we wait indefinitely
    /// and never fall back to text input, because the device has no keyboard.
    fn voice_is_usable(&self) -> bool {
        // On Mac, STT is never available
        if crate::platform::current() == crate::platform::Platform::Mac {
            return false;
        }
        if let Some(ref vi) = self.new_session_input {
            match vi.phase() {
                SttPhase::Failed(_) => false,
                // On Anbernic we never timeout during Loading — the model
                // takes ~40 s and there is no keyboard fallback.
                _ => true,
            }
        } else {
            true // no VoiceInput created yet, assume ok
        }
    }

    /// Returns true if STT is ready/usable for TextInput mode.
    /// See `voice_is_usable` for platform-aware timeout rationale.
    fn voice_is_usable_text_input(&self) -> bool {
        // On Mac, STT is never available
        if crate::platform::current() == crate::platform::Platform::Mac {
            return false;
        }
        if let Some(ref vi) = self.text_input {
            match vi.phase() {
                SttPhase::Failed(_) => false,
                _ => true,
            }
        } else {
            true
        }
    }

    /// Get current input text — from VoiceInput buffer or fallback text buffer.
    fn current_input_text(&self) -> String {
        if let Some(ref vi) = self.new_session_input {
            if !vi.text_buffer.is_empty() {
                return vi.text_buffer.clone();
            }
        }
        self.text_input_buffer.clone().unwrap_or_default()
    }

    /// Get current text input text for TextInput mode.
    fn current_text_input_text(&self) -> String {
        if let Some(ref vi) = self.text_input {
            if !vi.text_buffer.is_empty() {
                return vi.text_buffer.clone();
            }
        }
        self.text_followup_buffer.clone().unwrap_or_default()
    }

    /// Text currently being edited on the on-screen keyboard.
    /// In OSK edit mode the text lives in `osk_state`; otherwise it falls
    /// back to the voice-input buffers via the per-target getter.
    fn osk_editing_text(&self, target: InputMenuTarget) -> String {
        if self.osk_edit_target.is_some() {
            self.osk_state.text().to_string()
        } else {
            match target {
                InputMenuTarget::NewSession => self.current_input_text(),
                InputMenuTarget::FollowUp => self.current_text_input_text(),
                InputMenuTarget::KeyboardPath => self.osk_state.text().to_string(),
                InputMenuTarget::Answer => self
                    .answer
                    .as_ref()
                    .map(|st| st.custom_text())
                    .unwrap_or_default(),
            }
        }
    }

    /// Switch to Mode::KeyboardInput prefilled with `text`, in edit mode
    /// (cursor in the text field). Used by the InputActions → Edit item:
    /// dictated text becomes editable with the on-screen keyboard.
    fn begin_osk_edit(&mut self, text: String) {
        self.osk_state.clear();
        if !text.is_empty() {
            for ch in text.chars() {
                self.osk_state.insert_at_cursor(ch);
            }
        }
        // Start with the cursor in the text — that's the point of "Edit".
        // (clear() resets to grid mode; toggle_mode places the cursor at end.)
        if !self.osk_state.is_editing() {
            self.osk_state.toggle_mode();
        }
        self.text_edit_needs_focus = false;
        self.mode = Mode::KeyboardInput;
    }

    /// Leave OSK message-editing without sending: restore the edited text
    /// into the voice-input screen it came from (stashed VoiceInput keeps
    /// its STT engine — no reload on return).
    fn cancel_osk_edit(&mut self) {
        let text = self.osk_state.text().to_string();
        let target = self.osk_edit_target.take();
        self.osk_state.clear();
        match target {
            Some(InputMenuTarget::NewSession) => {
                let mut vi = self
                    .osk_stashed_voice_input
                    .take()
                    .unwrap_or_else(VoiceInput::new);
                vi.text_buffer = text.clone();
                self.new_session_input = Some(vi);
                self.text_input_buffer = Some(text);
                self.mode = Mode::NewSession;
            }
            Some(InputMenuTarget::FollowUp) => {
                let mut vi = self
                    .osk_stashed_voice_input
                    .take()
                    .unwrap_or_else(VoiceInput::new);
                vi.text_buffer = text.clone();
                self.text_input = Some(vi);
                self.text_followup_buffer = Some(text);
                self.mode = Mode::TextInput;
            }
            Some(InputMenuTarget::Answer) => {
                // Restore the (possibly stashed) voice input + edited text
                // back into the AnswerSelector custom-answer phase.
                let stashed = self.osk_stashed_voice_input.take();
                if let Some(ref mut st) = self.answer {
                    if let Some(vi) = stashed {
                        st.voice_input = Some(vi);
                    }
                    st.set_custom_text(text);
                } else if let Some(mut vi) = stashed {
                    vi.kill_server();
                }
                if self.answer.is_some() {
                    self.mode = Mode::AnswerSelector;
                } else {
                    self.enter_session_view();
                }
            }
            _ => {}
        }
    }

    // ── rendering ───────────────────────────────────────────────────────

    fn draw_dialog(&mut self, ctx: &egui::Context) {
        match &mut self.dialog {
            Dialog::None => {}
            Dialog::ClearConfirm { .. } => {
                egui::Window::new("confirm")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .frame(
                        egui::Frame::default()
                            .fill(PANEL_BG)
                            .stroke(egui::Stroke::new(DIALOG_BORDER_W, ACCENT_YELLOW))
                            .rounding(egui::Rounding::same(DIALOG_ROUNDING))
                            .inner_margin(egui::Margin::same(DIALOG_PADDING)),
                    )
                    .title_bar(false)
                    .show(ctx, |ui| {
                        ui.set_width(DIALOG_WIDTH_CLEAR);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Очистить поле ввода?")
                                    .color(WHITE)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            ui.add_space(DIALOG_TITLE_HINT_GAP);
                            ui.label(
                                egui::RichText::new("A: Да  B: Нет")
                                    .color(MUTED)
                                    .size(FONTS.ui.dim_size()),
                            );
                        });
                    });
            }

            Dialog::ProjectManage { .. } => {
                let path = self.project_manage_path.as_deref().unwrap_or("");
                let name = std::path::Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(path);
                let running = self.harness_running.get(path).copied().unwrap_or(false);

                let items = vec![
                    context_menu::MenuItem::new("Stop", running),
                    context_menu::MenuItem::new("Open", true),
                    context_menu::MenuItem::new("Remove", true),
                ];

                if let Dialog::ProjectManage { ref mut menu, .. } = self.dialog {
                    let action = menu.show(ctx, name, &items, ACCENT, 280.0);

                    match action {
                        context_menu::MenuAction::Cancelled => {
                            self.project_manage_path = None;
                            self.dialog = Dialog::None;
                        }
                        context_menu::MenuAction::Selected(idx) => {
                            let path = self.project_manage_path.clone().unwrap_or_default();
                            match idx {
                                0 => {
                                    eprintln!("[PI Link] stop harness for {}", path);
                                    self.rpc.stop_harness(&path);
                                }
                                1 => {
                                    self.rpc.connect_by_cwd(&path);
                                    self.project_manager.select_project(&path);
                                    self.schedule_model_restore();
                                    self.mode = Mode::Dashboard;
                                }
                                2 => {
                                    eprintln!("[PI Link] remove project {}", path);
                                    self.project_manager.remove_project(&path);
                                    let remaining = self.project_manager.recent_projects().len();
                                    if remaining == 0 {
                                        self.project_selector_cursor = 0;
                                    } else {
                                        self.project_selector_cursor = self
                                            .project_selector_cursor
                                            .min(remaining.saturating_sub(1));
                                    }
                                }
                                _ => {}
                            }
                            self.project_manage_path = None;
                            self.dialog = Dialog::None;
                        }
                        context_menu::MenuAction::None => {}
                    }
                }
            }
            Dialog::SendAsSteerOrFollowUp {
                ref mut menu,
                pending_text,
            } => {
                let items = vec![
                    context_menu::MenuItem::new("Send as Steering", true),
                    context_menu::MenuItem::new("Send as Follow-up", true),
                    context_menu::MenuItem::new("Save As Draft", true),
                ];

                // Menu owns cursor + reads keys from ctx — just call show()
                // Clone pending_text now so we can move it into match arms later.
                let pending_text = pending_text.clone();

                let action = menu.show(ctx, "Agent is working", &items, ACCENT_YELLOW, 320.0);

                match action {
                    context_menu::MenuAction::Cancelled => {
                        if self.osk_edit_target.is_some() {
                            // Came from OSK message-editing — restore the
                            // edited text into the voice screen it came from.
                            self.cancel_osk_edit();
                            self.dialog = Dialog::None;
                        } else {
                            // Return to TextInput so user can edit or discard
                            self.text_input = Some(VoiceInput::new_with_text(&pending_text));
                            self.text_followup_buffer = Some(pending_text);
                            self.text_edit_needs_focus = true;
                            self.mode = Mode::TextInput;
                            self.dialog = Dialog::None;
                        }
                    }
                    context_menu::MenuAction::Selected(idx) => {
                        // Drop the input
                        if let Some(mut vi) = self.text_input.take() {
                            vi.kill_server();
                        }
                        if let Some(mut vi) = self.osk_stashed_voice_input.take() {
                            vi.kill_server();
                        }
                        self.osk_edit_target = None;
                        self.osk_state.clear();
                        self.text_followup_buffer = None;
                        self.text_edit_needs_focus = false;

                        match idx {
                            0 => {
                                // Steer — redirect agent mid-task
                                let preview = if pending_text.len() > 60 {
                                    format!("{}…", &pending_text[..60])
                                } else {
                                    pending_text.clone()
                                };
                                eprintln!("[PI Link] sending steer: {}", preview);
                                self.rpc.send_steer(&pending_text);
                                self.session_scroll_offset = 0.0;
                                self.session_auto_scroll_bottom = true;
                                self.enter_session_view();
                            }
                            1 => {
                                // Follow-up — queue for after agent finishes
                                let preview = if pending_text.len() > 60 {
                                    format!("{}…", &pending_text[..60])
                                } else {
                                    pending_text.clone()
                                };
                                eprintln!("[PI Link] sending follow_up: {}", preview);
                                self.rpc.send_message(&pending_text);
                                self.session_scroll_offset = 0.0;
                                self.session_auto_scroll_bottom = true;
                                self.enter_session_view();
                            }
                            2 => {
                                // Save As Draft — save text and return to SessionView
                                self.followup_draft = Some(pending_text);
                                self.enter_session_view();
                            }
                            _ => {}
                        }
                        self.dialog = Dialog::None;
                    }
                    context_menu::MenuAction::None => {}
                }
            }
            // Input actions menu (Clear / Send / Edit) opened from NewSession /
            // TextInput / OSK message-editing.
            Dialog::InputActions { .. } => {
                let target = match self.dialog {
                    Dialog::InputActions { target, .. } => target,
                    _ => unreachable!(),
                };
                // "Edit" opens the on-screen keyboard with the dictated text
                // (NewSession / FollowUp only; hidden when we're ALREADY in
                // OSK message-editing — then it's Send / Clear only).
                let items = match target {
                    InputMenuTarget::NewSession | InputMenuTarget::FollowUp
                    | InputMenuTarget::Answer
                        if self.osk_edit_target.is_none() =>
                    {
                        vec![
                            context_menu::MenuItem::new("Send", true),
                            context_menu::MenuItem::new("Clear", true),
                            context_menu::MenuItem::new("Edit", true),
                        ]
                    }
                    _ => vec![
                        context_menu::MenuItem::new("Send", true),
                        context_menu::MenuItem::new("Clear", true),
                    ],
                };
                if let Dialog::InputActions { ref mut menu, .. } = self.dialog {
                    let action = menu.show(ctx, "Input", &items, ACCENT, 240.0);
                    match action {
                        context_menu::MenuAction::Cancelled => {
                            self.dialog = Dialog::None;
                        }
                        context_menu::MenuAction::Selected(idx) => {
                            match idx {
                                0 => {
                                    // Send
                                    match target {
                                        InputMenuTarget::NewSession => {
                                            let current_text = self.osk_editing_text(target);
                                            if !current_text.is_empty() {
                                                if let Some(mut vi) = self.new_session_input.take()
                                                {
                                                    vi.kill_server();
                                                }
                                                if let Some(mut vi) =
                                                    self.osk_stashed_voice_input.take()
                                                {
                                                    vi.kill_server();
                                                }
                                                self.osk_edit_target = None;
                                                self.osk_state.clear();
                                                self.text_input_buffer = None;
                                                self.text_edit_needs_focus = false;
                                                self.rpc.start_session(&current_text);
                                                self.session_scroll_offset = 0.0;
                                                self.session_auto_scroll_bottom = true;
                                                self.dialog = Dialog::None;
                                                self.enter_session_view();
                                            } else {
                                                self.dialog = Dialog::None;
                                            }
                                        }
                                        InputMenuTarget::FollowUp => {
                                            let current_text = self.osk_editing_text(target);
                                            if !current_text.is_empty() {
                                                let agent_working = self.rpc.current_session()
                                                    .map(|s| s.status == crate::session::SessionStatus::Working)
                                                    .unwrap_or(false);
                                                if agent_working {
                                                    // Hand off to the Steer / Follow-up menu.
                                                    self.dialog = Dialog::SendAsSteerOrFollowUp {
                                                        menu: context_menu::ContextMenu::new(),
                                                        pending_text: current_text,
                                                    };
                                                } else {
                                                    if let Some(mut vi) = self.text_input.take() {
                                                        vi.kill_server();
                                                    }
                                                    if let Some(mut vi) =
                                                        self.osk_stashed_voice_input.take()
                                                    {
                                                        vi.kill_server();
                                                    }
                                                    self.osk_edit_target = None;
                                                    self.osk_state.clear();
                                                    self.text_followup_buffer = None;
                                                    self.text_edit_needs_focus = false;
                                                    // If in view mode (relay), switch PI to this session first.
                                                    // Use switch_session_live() which skips get_messages
                                                    // (avoids infinite loading if get_messages never arrives).
                                                    if self.rpc.is_view_mode() {
                                                        if let Some(file) =
                                                            self.rpc.current_session_file()
                                                        {
                                                            self.rpc.switch_session_live(&file);
                                                        }
                                                    }
                                                    self.rpc.send_message_smart(&current_text);
                                                    self.session_scroll_offset = 0.0;
                                                    self.session_auto_scroll_bottom = true;
                                                    self.dialog = Dialog::None;
                                                    self.enter_session_view();
                                                }
                                            }
                                        }
                                        InputMenuTarget::Answer => {
                                            let text = self.osk_editing_text(target);
                                            if !text.is_empty() {
                                                if let Some(mut vi) =
                                                    self.osk_stashed_voice_input.take()
                                                {
                                                    vi.kill_server();
                                                }
                                                self.osk_edit_target = None;
                                                self.osk_state.clear();
                                                self.dialog = Dialog::None;
                                                self.answer_finish_value(text);
                                            } else {
                                                self.dialog = Dialog::None;
                                            }
                                        }
                                        InputMenuTarget::KeyboardPath => {
                                            let path = self.osk_state.text().to_string();
                                            if !path.is_empty() {
                                                // Validate the path via dispatcher before connecting.
                                                match self.rpc.validate_path(&path) {
                                                    Some(true) => {
                                                        // Path exists — connect and go to Dashboard.
                                                        self.rpc.connect_by_cwd(&path);
                                                        self.project_manager.select_project(&path);
                                                        self.schedule_model_restore();
                                                        self.osk_state.clear();
                                                        self.path_draft = None;
                                                        self.mode = Mode::Dashboard;
                                                    }
                                                    Some(false) => {
                                                        // Path does not exist — save as draft, return to ProjectSelector.
                                                        eprintln!(
                                                            "[PI Link] path does not exist: {}",
                                                            path
                                                        );
                                                        self.path_draft = Some(path.clone());
                                                        self.osk_state.clear();
                                                        self.path_error_alert = Some((
                                                            format!(
                                                                "✗ Path does not exist: {}",
                                                                path
                                                            ),
                                                            Instant::now(),
                                                        ));
                                                        self.mode = Mode::ProjectSelector;
                                                    }
                                                    None => {
                                                        // Dispatcher unreachable — save as draft, return to ProjectSelector.
                                                        eprintln!("[PI Link] dispatcher unreachable for path validation");
                                                        self.path_draft = Some(path);
                                                        self.osk_state.clear();
                                                        self.path_error_alert = Some((
                                                            "✗ Dispatcher unreachable".to_string(),
                                                            Instant::now(),
                                                        ));
                                                        self.mode = Mode::ProjectSelector;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    // Only clear the dialog if we didn't hand off to SendAsSteerOrFollowUp.
                                    if !matches!(self.dialog, Dialog::SendAsSteerOrFollowUp { .. })
                                    {
                                        self.dialog = Dialog::None;
                                    }
                                }
                                1 => {
                                    // Clear
                                    match target {
                                        InputMenuTarget::NewSession => {
                                            if self.osk_edit_target.is_some() {
                                                // OSK message-editing: clear the
                                                // keyboard text + stashed buffer.
                                                self.osk_state.clear();
                                                if let Some(ref mut vi) =
                                                    self.osk_stashed_voice_input
                                                {
                                                    vi.clear_all();
                                                }
                                                self.text_input_buffer = None;
                                            } else if crate::platform::current()
                                                == crate::platform::Platform::Anbernic
                                            {
                                                // Anbernic: switch to voice input
                                                if let Some(mut vi) = self.new_session_input.take()
                                                {
                                                    vi.kill_server();
                                                }
                                                self.new_session_input = Some(VoiceInput::new());
                                                self.text_input_buffer = None;
                                            } else {
                                                // Mac: clear text buffer, stay in text mode
                                                if let Some(ref mut vi) = self.new_session_input {
                                                    vi.clear_all();
                                                }
                                                if let Some(ref mut tb) = self.text_input_buffer {
                                                    tb.clear();
                                                }
                                            }
                                        }
                                        InputMenuTarget::FollowUp => {
                                            if self.osk_edit_target.is_some() {
                                                self.osk_state.clear();
                                                if let Some(ref mut vi) =
                                                    self.osk_stashed_voice_input
                                                {
                                                    vi.clear_all();
                                                }
                                                self.text_followup_buffer = None;
                                            } else if crate::platform::current()
                                                == crate::platform::Platform::Anbernic
                                            {
                                                // Anbernic: switch to voice input
                                                if let Some(mut vi) = self.text_input.take() {
                                                    vi.kill_server();
                                                }
                                                self.text_input = Some(VoiceInput::new());
                                                self.text_followup_buffer = None;
                                            } else {
                                                // Mac: clear text buffer, stay in text mode
                                                if let Some(ref mut vi) = self.text_input {
                                                    vi.clear_all();
                                                }
                                                if let Some(ref mut tb) = self.text_followup_buffer
                                                {
                                                    tb.clear();
                                                }
                                            }
                                        }
                                        InputMenuTarget::KeyboardPath => {
                                            self.osk_state.clear();
                                        }
                                        InputMenuTarget::Answer => {
                                            if self.osk_edit_target.is_some() {
                                                // OSK message-editing: clear the
                                                // keyboard text + stashed buffer.
                                                self.osk_state.clear();
                                                if let Some(ref mut vi) =
                                                    self.osk_stashed_voice_input
                                                {
                                                    vi.clear_all();
                                                }
                                            } else if let Some(ref mut st) = self.answer {
                                                if let Some(ref mut vi) = st.voice_input {
                                                    vi.clear_all();
                                                }
                                                st.text_buffer = Some(String::new());
                                            }
                                        }
                                    }
                                    self.dialog = Dialog::None;
                                }
                                2 => {
                                    // Edit — switch to the on-screen keyboard
                                    // (edit mode) with the dictated text loaded.
                                    // The VoiceInput widget is stashed so its STT
                                    // engine survives (no reload on return).
                                    match target {
                                        InputMenuTarget::NewSession => {
                                            let text = self.current_input_text();
                                            self.osk_stashed_voice_input =
                                                self.new_session_input.take();
                                            self.text_input_buffer = Some(text.clone());
                                            self.osk_edit_target = Some(target);
                                            self.begin_osk_edit(text);
                                        }
                                        InputMenuTarget::FollowUp => {
                                            let text = self.current_text_input_text();
                                            self.osk_stashed_voice_input = self.text_input.take();
                                            self.text_followup_buffer = Some(text.clone());
                                            self.osk_edit_target = Some(target);
                                            self.begin_osk_edit(text);
                                        }
                                        InputMenuTarget::Answer => {
                                            let text = self
                                                .answer
                                                .as_ref()
                                                .map(|st| st.custom_text())
                                                .unwrap_or_default();
                                            let stashed = self
                                                .answer
                                                .as_mut()
                                                .and_then(|st| st.voice_input.take());
                                            self.osk_stashed_voice_input = stashed;
                                            self.osk_edit_target = Some(target);
                                            self.begin_osk_edit(text);
                                        }
                                        InputMenuTarget::KeyboardPath => {}
                                    }
                                    self.dialog = Dialog::None;
                                }
                                _ => {}
                            }
                        }
                        context_menu::MenuAction::None => {}
                    }
                }
            }
            Dialog::Settings { .. } => {
                let host_ip = self.rpc.dispatcher_endpoint();
                let host_ip_label = format!("Host IP: {}", host_ip);

                let items = vec![
                    context_menu::MenuItem::new("Theme", false),
                    context_menu::MenuItem::new(&host_ip_label, false),
                ];

                if let Dialog::Settings { ref mut menu } = self.dialog {
                    let action = menu.show(ctx, "Settings", &items, ACCENT, 340.0);

                    match action {
                        context_menu::MenuAction::Cancelled => {
                            self.dialog = Dialog::None;
                        }
                        _ => {
                            // Theme / Host IP are disabled — shouldn't be selectable,
                            // but close the menu just in case.
                            self.dialog = Dialog::None;
                        }
                    }
                }
            }
        }
    }

    fn draw_provider_selector(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                let av = self.rpc.model_availability();
                ScreenHeader::new("Select Provider").draw_with_availability(ui, &av);
                ui.add_space(SECTION_SPACING_Y);

                let _content_h = ui.available_height() - HINT_BAR_RESERVED;

                match av {
                    crate::session::ModelAvailability::ConnectingRelay { .. } => {
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        ui.vertical_centered(|ui| {
                            ui.add_space(_content_h / 4.0);
                            ui.label(
                                egui::RichText::new("Connecting to PI relay")
                                    .color(ACCENT_YELLOW)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(spinner)
                                    .color(WHITE)
                                    .size(FONTS.ui.main_size() * 2.0)
                                    .strong(),
                            );
                        });
                    }
                    crate::session::ModelAvailability::StartingPi { elapsed_secs } => {
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        let title = format!("Starting PI daemon  [{elapsed_secs:.0}s]");
                        ui.vertical_centered(|ui| {
                            ui.add_space(_content_h / 4.0);
                            ui.label(
                                egui::RichText::new(&title)
                                    .color(ACCENT_YELLOW)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(spinner)
                                    .color(WHITE)
                                    .size(FONTS.ui.main_size() * 2.0)
                                    .strong(),
                            );
                        });
                    }
                    crate::session::ModelAvailability::RelayUnavailable { .. } => {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), _content_h.max(0.0)),
                            |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(_content_h / 4.0);
                                    ui.label(
                                        egui::RichText::new("PI relay unreachable")
                                            .color(egui::Color32::from_rgb(220, 50, 50))
                                            .size(FONTS.ui.main_size())
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Make sure the relay is running")
                                            .color(MUTED)
                                            .size(FONTS.ui.dim_size()),
                                    );
                                });
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(_)
                        if self.cached_providers.is_empty() =>
                    {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), _content_h.max(0.0)),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("(no providers available)")
                                        .color(MUTED)
                                        .size(FONTS.ui.main_size()),
                                );
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(_) => {
                        self.provider_selector
                            .draw(ui, &self.cached_providers, _content_h);
                    }
                }

                // Push HintBar to panel bottom
                let remaining = ui.available_height() - HINT_BAR_RESERVED;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                HintBar::show_from_slice(ui, &hint_select_back());
            });
    }

    fn draw_model_selector(&mut self, ctx: &egui::Context) {
        // Build filtered model list for the selected provider
        let filtered: Vec<Model> = self
            .rpc
            .available_models()
            .iter()
            .filter(|m| Some(&m.provider) == self.selected_provider.as_ref())
            .cloned()
            .collect();

        let provider_label = self.selected_provider.as_deref().unwrap_or("unknown");
        let header_title = format!("Select Model — {}", provider_label);

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                let av = self.rpc.model_availability();
                ScreenHeader::new(&header_title).draw_with_availability(ui, &av);
                ui.add_space(SECTION_SPACING_Y);

                let _content_h = ui.available_height() - HINT_BAR_RESERVED;

                match av {
                    crate::session::ModelAvailability::ConnectingRelay { .. } => {
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        ui.vertical_centered(|ui| {
                            ui.add_space(_content_h / 4.0);
                            ui.label(
                                egui::RichText::new("Connecting to PI relay")
                                    .color(ACCENT_YELLOW)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(spinner)
                                    .color(WHITE)
                                    .size(FONTS.ui.main_size() * 2.0)
                                    .strong(),
                            );
                        });
                    }
                    crate::session::ModelAvailability::StartingPi { elapsed_secs } => {
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        let title = format!("Starting PI daemon  [{elapsed_secs:.0}s]");
                        ui.vertical_centered(|ui| {
                            ui.add_space(_content_h / 4.0);
                            ui.label(
                                egui::RichText::new(&title)
                                    .color(ACCENT_YELLOW)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(spinner)
                                    .color(WHITE)
                                    .size(FONTS.ui.main_size() * 2.0)
                                    .strong(),
                            );
                        });
                    }
                    crate::session::ModelAvailability::RelayUnavailable { .. } => {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), _content_h.max(0.0)),
                            |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(_content_h / 4.0);
                                    ui.label(
                                        egui::RichText::new("PI relay unreachable")
                                            .color(egui::Color32::from_rgb(220, 50, 50))
                                            .size(FONTS.ui.main_size())
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Make sure the relay is running")
                                            .color(MUTED)
                                            .size(FONTS.ui.dim_size()),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "  PI_RPC_HOST={}",
                                            std::env::var("PI_RPC_HOST").unwrap_or_else(|_| {
                                                crate::platform::current().default_rpc_host().into()
                                            })
                                        ))
                                        .color(MUTED)
                                        .size(FONTS.ui.dim_size()),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "  PI_RPC_PORT={}",
                                            std::env::var("PI_RPC_PORT").unwrap_or_else(|_| {
                                                crate::platform::current()
                                                    .default_rpc_port()
                                                    .to_string()
                                            })
                                        ))
                                        .color(MUTED)
                                        .size(FONTS.ui.dim_size()),
                                    );
                                });
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(_) if filtered.is_empty() => {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), _content_h.max(0.0)),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("(no models for this provider)")
                                        .color(MUTED)
                                        .size(FONTS.ui.main_size()),
                                );
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(_) => {
                        self.model_selector.draw(ui, &filtered, _content_h);
                    }
                }

                // Push HintBar to panel bottom
                let remaining = ui.available_height() - HINT_BAR_RESERVED;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                // ── Bottom hint bar ─────────────────────────────────────────
                HintBar::show_from_slice(ui, &hint_select_back());
            });
    }

    fn draw_session_view(&mut self, ctx: &egui::Context) {
        // If we were waiting for historical messages to load and they're
        // now available, enable auto-scroll to bottom.
        if self.session_pending_auto_scroll && !self.rpc.is_loading_history() {
            self.session_auto_scroll_bottom = true;
            self.session_pending_auto_scroll = false;
        }
        let session = match self.rpc.current_session() {
            Some(s) => s.clone(),
            None => {
                self.mode = Mode::Dashboard;
                return;
            }
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                // ── Multi-zone header ─────────────────────────────────────
                //
                // Layout:  [Left: model + thinking] [Center: 125x125 image] [Right: status + tokens]
                //
                // Left and right columns are each split vertically into two zones.
                // All zones have 2px border with rounded corners.
                // Interactive zones (left column) can be focused with Tab.
                let model_text = self
                    .rpc
                    .current_model()
                    .map(|m| m.display_name())
                    .unwrap_or_else(|| "\u{2026}".to_string());
                let tokens_text = self.rpc.token_usage().display_tokens();
                let cost_text = self.rpc.token_usage().display_cost();
                // Resolve display state: system override (loading_history) wins,
                // otherwise use the real-time tracked state from streaming events.
                let display_state =
                    DisplayState::resolve(self.rpc.display_state(), self.rpc.is_loading_history());
                use crate::status_images::StatusColorKind;
                let (status_text, status_col) = match display_state.status_color_kind() {
                    StatusColorKind::Working => (display_state.label(), STATUS_WORKING),
                    StatusColorKind::Waiting => (display_state.label(), STATUS_WAITING),
                    StatusColorKind::Done => (display_state.label(), STATUS_DONE),
                };
                let thinking_text = self.rpc.thinking_level().label();

                let header_w = ui.available_width().max(0.0);
                let header_h = SESSION_HEADER_H;
                let img_size = header_h; // square: width = height
                let gap = SESSION_HEADER_GAP;
                let side_w = ((header_w - img_size - gap * 2.0) / 2.0).max(60.0);
                let half_h = (header_h - gap) / 2.0;
                let border_w = SESSION_HEADER_BORDER_W;
                let rounding = egui::Rounding::same(SESSION_HEADER_ROUNDING);
                let pad = SESSION_HEADER_PAD;
                let focus = self.session_header_focus;

                // Allocate the full header area
                let (header_rect, _) =
                    ui.allocate_exact_size(egui::vec2(header_w, header_h), egui::Sense::hover());
                let painter = ui.painter();

                // Column X positions
                let left_x = header_rect.min.x;
                let center_x = left_x + side_w + gap;
                let right_x = center_x + img_size + gap;

                // ── Left-top: Model name (focus zone 0) ────────────────
                let lt_rect = egui::Rect::from_min_size(
                    egui::pos2(left_x, header_rect.min.y),
                    egui::vec2(side_w, half_h),
                );
                let lt_border_col = if focus == 0 { ACCENT_YELLOW } else { ACCENT };
                painter.rect_stroke(
                    lt_rect,
                    rounding,
                    egui::Stroke::new(border_w, lt_border_col),
                );
                // Model name: provider (gray, 1 line) + model name (white, max 2 lines)
                {
                    let text_rect = lt_rect.shrink(pad);
                    // Split model_text into provider and model_name
                    let (provider, model_name) = if let Some(slash_pos) = model_text.find('/') {
                        (&model_text[..slash_pos], &model_text[slash_pos + 1..])
                    } else {
                        ("", model_text.as_str())
                    };
                    // Font sizes: smaller for better fit
                    let provider_size = FONTS.ui.dim_size() - 1.0; // ~14px
                    let model_size = FONTS.ui.main_size() - 2.0; // ~16px
                    let provider_font = egui::FontId::proportional(provider_size);
                    let model_font = egui::FontId::proportional(model_size);
                    // Layout provider (gray, 1 line)
                    let provider_galley = if !provider.is_empty() {
                        Some(ui.fonts(|f| {
                            f.layout_no_wrap(provider.to_string(), provider_font.clone(), DIM)
                        }))
                    } else {
                        None
                    };
                    // Layout model name (white, max 2 lines)
                    let model_galley = ui.fonts(|f| {
                        let job = egui::text::LayoutJob {
                            sections: vec![egui::text::LayoutSection {
                                leading_space: 0.0,
                                byte_range: (0..model_name.len()).into(),
                                format: egui::text::TextFormat {
                                    font_id: model_font.clone(),
                                    color: WHITE,
                                    ..Default::default()
                                },
                            }],
                            text: model_name.to_string(),
                            wrap: egui::text::TextWrapping {
                                max_width: text_rect.width().max(20.0),
                                max_rows: 2,
                                break_anywhere: true,
                                overflow_character: Some('\u{2026}'),
                            },
                            first_row_min_height: 0.0,
                            halign: egui::Align::Min,
                            justify: false,
                            break_on_newline: true,
                            round_output_size_to_nearest_ui_point: true,
                        };
                        f.layout_job(job)
                    });
                    // Calculate total height for vertical centering
                    let line_spacing = 2.0;
                    let provider_h = provider_galley.as_ref().map(|g| g.size().y).unwrap_or(0.0);
                    let model_h = model_galley.size().y;
                    let total_h = if provider_galley.is_some() {
                        provider_h + line_spacing + model_h
                    } else {
                        model_h
                    };
                    // Draw centered vertically
                    let mut y = text_rect.center().y - total_h / 2.0;
                    // Provider line (gray)
                    if let Some(ref pg) = provider_galley {
                        let pg_x = text_rect.center().x - pg.size().x / 2.0;
                        painter.galley(egui::pos2(pg_x, y), pg.clone(), DIM);
                        y += provider_h + line_spacing;
                    }
                    // Model name line(s) (white)
                    let mg_x = text_rect.center().x - model_galley.size().x / 2.0;
                    painter.galley(egui::pos2(mg_x, y), model_galley, WHITE);
                }

                // ── Left-bottom: Thinking indicator (focus zone 1) ─────
                let lb_rect = egui::Rect::from_min_size(
                    egui::pos2(left_x, lt_rect.max.y + gap),
                    egui::vec2(side_w, half_h),
                );
                let lb_border_col = if focus == 1 { ACCENT_YELLOW } else { ACCENT };
                painter.rect_stroke(
                    lb_rect,
                    rounding,
                    egui::Stroke::new(border_w, lb_border_col),
                );
                // Thinking level text, centered, color by level
                {
                    let text_rect = lb_rect.shrink(pad);
                    // Font: main size + 2pt for emphasis
                    let think_font = egui::FontId::proportional(FONTS.ui.main_size() + 2.0);
                    // Color based on thinking level
                    let think_col = match self.rpc.thinking_level() {
                        crate::session::ThinkingLevel::Off => DIM,
                        crate::session::ThinkingLevel::Minimal => {
                            egui::Color32::from_rgb(180, 100, 255)
                        } // bright purple
                        crate::session::ThinkingLevel::Low => ACCENT_PURPLE,
                        crate::session::ThinkingLevel::Medium => ACCENT_GREEN,
                        crate::session::ThinkingLevel::High => ACCENT_YELLOW,
                        crate::session::ThinkingLevel::XHigh => {
                            egui::Color32::from_rgb(255, 165, 0)
                        } // orange
                        crate::session::ThinkingLevel::Max => ACCENT_RED,
                    };
                    painter.text(
                        text_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        thinking_text,
                        think_font,
                        think_col,
                    );
                    // Hint: [A] cycle (when focused)
                    if focus == 1 {
                        let hint_font = FONTS.ui.dim_font_id();
                        painter.text(
                            egui::pos2(text_rect.center().x, text_rect.max.y - 2.0),
                            egui::Align2::CENTER_BOTTOM,
                            "[A] cycle",
                            hint_font,
                            DIM,
                        );
                    }
                }

                // ── Center: Status image (125x125 square, vertically centered) ─
                let center_rect = egui::Rect::from_min_size(
                    egui::pos2(center_x, header_rect.center().y - img_size / 2.0),
                    egui::vec2(img_size, img_size),
                );
                painter.rect_stroke(center_rect, rounding, egui::Stroke::new(border_w, ACCENT));
                // Draw status image centered in the square.
                // For AssistantText we use the talking animation (looped frames)
                // instead of the static assistant image.
                if let Some(ref images) = self.status_images {
                    let time = ctx.input(|i| i.time);
                    let tex = if display_state == DisplayState::AssistantText {
                        images.talking_frame(time)
                    } else {
                        images.for_display_state(&display_state)
                    };
                    let tex_size = tex.size_vec2();
                    let avail = egui::vec2(img_size - pad * 2.0, img_size - pad * 2.0);
                    let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y).min(1.0);
                    let draw_size = egui::vec2(tex_size.x * scale, tex_size.y * scale);
                    let draw_pos = egui::pos2(
                        center_rect.center().x - draw_size.x / 2.0,
                        center_rect.center().y - draw_size.y / 2.0,
                    );
                    let draw_rect = egui::Rect::from_min_size(draw_pos, draw_size);
                    painter.image(
                        tex.id(),
                        draw_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }

                // ── Right-top: Status + connection dot ─────────────────
                let rt_rect = egui::Rect::from_min_size(
                    egui::pos2(right_x, header_rect.min.y),
                    egui::vec2(side_w, half_h),
                );
                painter.rect_stroke(rt_rect, rounding, egui::Stroke::new(border_w, ACCENT));
                // Status text + connection dot, centered
                {
                    let text_rect = rt_rect.shrink(pad);
                    let status_font = FONTS.ui.main_font_id();
                    // Connection dot (right side)
                    let dot_col = match self.rpc.state() {
                        crate::session::RpcState::Connected => STATUS_DONE,
                        crate::session::RpcState::Connecting => ACCENT_YELLOW,
                        crate::session::RpcState::Error(_) => egui::Color32::from_rgb(220, 50, 50),
                        crate::session::RpcState::Disconnected => MUTED,
                    };
                    let dot_glyph = match self.rpc.state() {
                        crate::session::RpcState::Connected => "\u{25cf}",
                        crate::session::RpcState::Connecting => "\u{25cc}",
                        crate::session::RpcState::Error(_) => "\u{2717}",
                        crate::session::RpcState::Disconnected => "\u{25cb}",
                    };
                    let dot_font = FONTS.ui.dim_font_id();
                    // Status label centered
                    painter.text(
                        text_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        status_text,
                        status_font,
                        status_col,
                    );
                    // Connection dot at right edge, vertically centered
                    painter.text(
                        egui::pos2(text_rect.max.x, text_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        dot_glyph,
                        dot_font,
                        dot_col,
                    );
                }

                // ── Right-bottom: Tokens / cost ────────────────────────
                let rb_rect = egui::Rect::from_min_size(
                    egui::pos2(right_x, rt_rect.max.y + gap),
                    egui::vec2(side_w, half_h),
                );
                painter.rect_stroke(rb_rect, rounding, egui::Stroke::new(border_w, ACCENT));
                {
                    let text_rect = rb_rect.shrink(pad);
                    // Line 1: tokens "41k/1M (4%)" — white, centered
                    let tok_font = FONTS.ui.main_font_id();
                    painter.text(
                        egui::pos2(text_rect.center().x, text_rect.center().y - 6.0),
                        egui::Align2::CENTER_BOTTOM,
                        &tokens_text,
                        tok_font,
                        WHITE,
                    );
                    // Line 2: cost "$0.03" — larger, ACCENT_YELLOW, centered
                    if !cost_text.is_empty() {
                        let cost_font = FONTS.header.font_id();
                        painter.text(
                            egui::pos2(text_rect.center().x, text_rect.center().y + 6.0),
                            egui::Align2::CENTER_TOP,
                            &cost_text,
                            cost_font,
                            ACCENT_YELLOW,
                        );
                    }
                }

                ui.add_space(SECTION_SPACING_Y);

                // Messages area with frame — full scroll, no pagination.
                //
                // We draw the cyan border via painter (NOT egui::Frame) because
                // Frame does NOT reliably propagate width constraints to its
                // inner UI — text inside Frame::show { ... ScrollArea ... } was
                // overflowing the viewport instead of wrapping.
                //
                // The frame stops above the hintbar area so the HintBar sits
                // visually below the border, with HINT_BAR_GAP spacing.
                let avail_w = ui.available_width().max(0.0);
                let avail_h = ui.available_height().max(0.0);

                if avail_h > 0.0 {
                    // Allocate the messages area.
                    let pad = 6.0;

                    // Content area for messages.
                    let border_h = (avail_h - HINT_BAR_RESERVED).max(0.0);
                    let border_rect = egui::Rect::from_min_size(
                        egui::pos2(ui.cursor().min.x, ui.cursor().min.y),
                        egui::vec2(avail_w, border_h),
                    );

                    // Content area shrunk by the border padding.
                    let content_rect = egui::Rect::from_min_max(
                        egui::pos2(border_rect.min.x + pad, border_rect.min.y + pad),
                        egui::pos2(border_rect.max.x - pad, border_rect.max.y - pad),
                    );

                    // ScrollArea rect: extend past the panel margin so the
                    // scrollbar sits SCROLLBAR_MARGIN from the screen edge.
                    // border_rect.max.x = screen_edge - PANEL_MARGIN_H, so
                    // we add PANEL_MARGIN_H back to reach the screen edge.
                    let scroll_rect = egui::Rect::from_min_max(
                        content_rect.min,
                        egui::pos2(
                            border_rect.max.x + PANEL_MARGIN_H - SCROLLBAR_MARGIN,
                            content_rect.max.y,
                        ),
                    );

                    // Allocate a child UI inside the scroll rect and put
                    // a ScrollArea there.
                    let scroll_in = self.session_scroll_offset;
                    let page_step = content_rect.height();
                    let scroll_result =
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
                            // ─ Wrap width: capture BEFORE running children ──
                            //
                            // If a long un-wrapped child (ToolResult traceback, code block,
                            // monospace inline code) stretches the ScrollArea's internal
                            // `content_width`, egui remembers it across frames because of
                            // `auto_shrink(false)`. After that `ui.available_width()`
                            // returns the stretched value for every following LayoutJob
                            // — causing paragraphs to wrap at the wrong column and leak
                            // past the cyan border.
                            //
                            // Fix: capture the real border width up-front and pass it
                            // to every message renderer; also lock the child ui's width
                            // so `available_width` stays pinned for nested layouts.
                            let wrap_width = content_rect.width().max(0.0);

                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .vertical_scroll_offset(scroll_in)
                                .show(ui, |ui| {
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.set_width(wrap_width);
                                            ui.spacing_mut().item_spacing.y = MESSAGE_SPACING_Y;
                                            for (msg_idx, msg) in
                                                session.messages.iter().enumerate()
                                            {
                                                render_message(ui, msg, ctx, wrap_width, msg_idx);
                                            }
                                        },
                                    );
                                })
                        });
                    // Persist current scroll offset so keyboard ↑/↓/Q/Z and
                    // mouse-wheel updates stick between frames.
                    let new_offset = scroll_result.inner.state.offset.y;
                    // Auto-scroll to bottom: after the first render we know the
                    // real content size.  Jump to the bottom so the latest
                    // message is visible.  On subsequent frames the offset is
                    // already at the bottom and this is a no-op.
                    if self.session_auto_scroll_bottom {
                        // Every frame: compute max offset from real content
                        // size and pin to the bottom.  This handles the async
                        // load case — when messages arrive and content grows,
                        // the next frame automatically follows.
                        let content_h = scroll_result.inner.content_size.y;
                        let viewport_h = content_rect.height();
                        let max_offset = (content_h - viewport_h).max(0.0);
                        self.session_scroll_offset = max_offset;
                    } else {
                        self.session_scroll_offset = new_offset;
                        // Re-engage auto-scroll once the user has scrolled back
                        // to the bottom (↓/PageDown repeatedly or mouse wheel).
                        // egui clamps the offset to the real content size, so
                        // "at bottom" == new_offset >= max_offset. From that
                        // moment streaming output follows automatically again.
                        // Note: this only triggers when the view is genuinely
                        // pinned to the bottom — a mid-content position stays
                        // unpinned, so ↑/PageUp still disables following.
                        if should_reengage_auto_scroll(
                            new_offset,
                            scroll_result.inner.content_size.y,
                            content_rect.height(),
                        ) {
                            self.session_auto_scroll_bottom = true;
                        }
                    }
                    self.session_page_step = page_step;

                    // Advance cursor past the messages area so the
                    // standard HintBar pattern can push to the bottom.
                    ui.advance_cursor_after_rect(border_rect);

                    // Push HintBar to panel bottom
                    let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                    if remaining > 0.0 {
                        ui.add_space(remaining);
                    }

                    // Bottom hint bar (separator line drawn by the widget)
                    HintBar::show_from_slice(ui, &hint_session_text());
                }
            });
    }

    fn draw_project_selector(&mut self, ctx: &egui::Context) {
        // One-shot: sync discovered project dirs from PI agent session storage.
        if !self.dirs_synced {
            self.dirs_synced = true;
            if let Some(dirs) = self.rpc.fetch_project_dirs() {
                eprintln!(
                    "[PI Link] discovered {} project dirs from PI agent sessions",
                    dirs.len()
                );
                self.project_manager.merge_discovered_dirs(&dirs);
            }
        }

        // Refresh the per-project harness-running cache from the dispatcher
        // (throttled ~1.5s). The dispatcher is the source of truth.
        let stale = self
            .harness_running_at
            .map(|t| t.elapsed().as_secs_f32() > 1.5)
            .unwrap_or(true);
        if stale {
            if let Some(list) = self.rpc.dispatcher_harness_list() {
                self.dispatcher_alive = true;
                self.harness_running.clear();
                for (cwd, status) in list {
                    self.harness_running.insert(cwd, status == "running");
                }
                self.harness_running_at = Some(Instant::now());
            } else {
                self.dispatcher_alive = false;
            }
            // Also mark the project we're currently connected to as running.
            if let Some(p) = self.project_manager.current_project_path() {
                if matches!(self.rpc.state(), crate::session::RpcState::Connected) {
                    self.harness_running.insert(p.to_string(), true);
                }
            }
        }

        let projects = self.project_manager.recent_projects();
        let total = projects.len() + 1; // last item is always [+]
        let cursor = self.project_selector_cursor.min(total.saturating_sub(1));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(BG)
                    .inner_margin(egui::Margin {
                        left: PANEL_MARGIN_H,
                        right: PANEL_MARGIN_H,
                        top: PANEL_MARGIN_TOP,
                        bottom: PANEL_MARGIN_BOTTOM,
                    }),
            )
            .show(ctx, |ui| {
                ScreenHeader::new("Select Project")
                    .draw(ui, &self.rpc);
                ui.add_space(SECTION_SPACING_Y);

                // Dispatcher health banner — shown when the control plane is
                // unreachable (user forgot to start it). Without it, selecting
                // a project would just fail.
                if !self.dispatcher_alive {
                    let banner = egui::Frame::default()
                        .fill(egui::Color32::from_rgb(60, 30, 30))
                        .stroke(egui::Stroke::new(1.0, ACCENT_RED))
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::same(8.0));
                    banner.show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("✗ PI dispatcher not running")
                                .color(ACCENT_RED)
                                .size(FONTS.ui.main_size())
                                .strong(),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Start it on the host:  python3 _stage/relay/pi_dispatcher.py --port {}",
                                std::env::var("PI_RPC_PORT").unwrap_or_else(|_| "9900".to_string())
                            ))
                            .color(MUTED)
                            .size(FONTS.ui.dim_size()),
                        );
                    });
                    ui.add_space(SECTION_SPACING_Y);
                }

                // Path validation error alert — auto-dismiss after 5 seconds.
                const PATH_ERROR_ALERT_SECS: f32 = 5.0;
                if let Some((_, born)) = &self.path_error_alert {
                    if born.elapsed().as_secs_f32() >= PATH_ERROR_ALERT_SECS {
                        self.path_error_alert = None;
                    }
                }
                if let Some((ref msg, _)) = self.path_error_alert {
                    let banner = egui::Frame::default()
                        .fill(egui::Color32::from_rgb(60, 30, 30))
                        .stroke(egui::Stroke::new(1.0, ACCENT_RED))
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::same(8.0));
                    banner.show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(msg.as_str())
                                .color(ACCENT_RED)
                                .size(FONTS.ui.main_size())
                                .strong(),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("Path saved as draft — try again with [+]")
                                .color(MUTED)
                                .size(FONTS.ui.dim_size()),
                        );
                    });
                    ui.add_space(SECTION_SPACING_Y);
                }

                // Reserve space for the hint bar at the bottom.
                let list_max_h = (ui.available_height() - HINT_BAR_RESERVED).max(40.0);

                // Extend ScrollArea rect to the right so the scrollbar sits
                // SCROLLBAR_MARGIN from the screen edge.
                let avail_w = ui.available_width().max(0.0);
                let scroll_w = avail_w + PANEL_MARGIN_H - SCROLLBAR_MARGIN;
                let scroll_rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(scroll_w, list_max_h),
                );

                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(scroll_rect),
                    |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(list_max_h)
                        .show(ui, |ui| {

                        if projects.is_empty() {
                            // No projects yet — only [+] shown
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new("No projects yet")
                                    .color(DIM)
                                    .size(FONTS.ui.main_size()),
                            );
                            ui.add_space(4.0);
                            let col = if cursor == 0 { ACCENT } else { MUTED };
                            let prefix = if cursor == 0 { "→ " } else { "" };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                if !prefix.is_empty() {
                                    ui.label(
                                        egui::RichText::new(prefix)
                                            .color(col)
                                            .size(FONTS.ui.main_size())
                                            .strong(),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new("+ Add project")
                                        .color(col)
                                        .size(FONTS.ui.main_size())
                                        .strong(),
                                );
                            });
                        } else {
                            let row_spacing = 4.0;

                            for (i, proj_path) in projects.iter().enumerate() {
                                let is_cursor = i == cursor;
                                let is_default = self.project_manager.current_project_path()
                                    .map(|d| d == proj_path.as_str())
                                    .unwrap_or(false);

                                let name = std::path::Path::new(proj_path)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(proj_path);

                                let prefix = if is_cursor { "→ " } else { "" };
                                let star = if is_default { "★" } else { "" };
                                let col = if is_cursor { ACCENT } else { WHITE };
                                let display = ProjectManager::display_path(proj_path);

                                // Running indicator: ● warm harness, ○ none.
                                let running = self.harness_running.get(proj_path).copied().unwrap_or(false);
                                let (dcol, dglyph) = if running {
                                    (STATUS_DONE, "●")
                                } else {
                                    (DIM, "○")
                                };

                                // Line 1: cursor arrow + project name + star + indicator (right-aligned)
                                let row1_resp = ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    if !prefix.is_empty() {
                                        ui.label(
                                            egui::RichText::new(prefix)
                                                .color(col)
                                                .size(FONTS.ui.main_size())
                                                .strong(),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(name)
                                            .color(col)
                                            .size(FONTS.ui.main_size())
                                            .strong(),
                                    );
                                    if !star.is_empty() {
                                        ui.label(
                                            egui::RichText::new(star)
                                                .color(col)
                                                .size(FONTS.ui.main_size()),
                                        );
                                    }
                                    // Push indicator to the right edge
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(
                                            egui::RichText::new(dglyph)
                                                .color(dcol)
                                                .size(FONTS.ui.main_size()),
                                        );
                                    });
                                });

                                // Auto-scroll: keep the cursor item visible inside ScrollArea.
                                if is_cursor {
                                    row1_resp.response.scroll_to_me(Some(egui::Align::Center));
                                }

                                // Line 2: display path (wraps on narrow screens)
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    // Indent to align with the name (after cursor arrow only, indicator is now right-aligned)
                                    ui.add_space(if is_cursor { FONTS.ui.main_size() } else { 0.0 });
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&display)
                                                .color(MUTED)
                                                .size(FONTS.ui.dim_size()),
                                        ).wrap()
                                    );
                                });

                                if i < projects.len() - 1 {
                                    ui.add_space(row_spacing);
                                }
                            }

                            // ── Separator + [+] ─────────────────────────────
                            ui.add_space(row_spacing);
                            let avail_w = ui.available_width().max(0.0);
                            ui.painter().hline(
                                ui.cursor().min.x..=(ui.cursor().min.x + avail_w),
                                ui.cursor().min.y,
                                egui::Stroke::new(1.0, DIM),
                            );
                            ui.add_space(row_spacing);

                            let is_add_cursor = cursor == projects.len();
                            let add_col = if is_add_cursor { ACCENT } else { MUTED };
                            let add_prefix = if is_add_cursor { "→ " } else { "" };
                            let add_resp = ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                if !add_prefix.is_empty() {
                                    ui.label(
                                        egui::RichText::new(add_prefix)
                                            .color(add_col)
                                            .size(FONTS.ui.main_size())
                                            .strong(),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new("+ Add project")
                                        .color(add_col)
                                        .size(FONTS.ui.main_size())
                                        .strong(),
                                );
                            });
                            if is_add_cursor {
                                add_resp.response.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    }); // ScrollArea
                }); // allocate_new_ui

                // Push remaining space to pin HintBar to panel bottom.
                // After list_frame, available_height should be ~HINT_BAR_RESERVED
                // if the list is long, or more if the list is short.
                let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                // ── Bottom hint bar ─────────────────────────────────────────
                HintBar::show_from_slice(ui, &hint_project());
            });
    }

    fn draw_keyboard_input(&mut self, ctx: &egui::Context) {
        use crate::hint_bar::{hint_keyboard_edit, hint_keyboard_normal};
        use crate::on_screen_keyboard::{
            BACKSPACE, CLEAR, LANG_TOGGLE, MAX_VISIBLE_LINES, NEWLINE,
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                // Header shows screen + language + mode.
                let lang_str = self.osk_state.lang().label();
                let mode_str = if self.osk_state.is_editing() {
                    "Edit"
                } else {
                    "Keyboard"
                };
                let screen_str = if self.osk_edit_target.is_some() {
                    "Edit Text"
                } else {
                    "Add Project"
                };
                ScreenHeader::new(&format!("{} · {} · {}", screen_str, lang_str, mode_str))
                    .draw(ui, &self.rpc);
                ui.add_space(SECTION_SPACING_Y);

                let editing = self.osk_state.is_editing();

                // ── Input field: fixed height = MAX_VISIBLE_LINES × line_h ─────
                // Message editing keeps the 1x font so 3+ lines of dictated
                // text fit above the keyboard; path editing keeps its 3x
                // comfort font.
                let font_size_input = if self.osk_edit_target.is_some() {
                    FONTS.ui.main_size()
                } else if self.osk_state.is_editing() {
                    FONTS.ui.main_size() * 3.0
                } else {
                    FONTS.ui.main_size()
                };
                // Line height depends on edit mode (3x) or normal (1x).
                let line_h = font_size_input * 1.6;

                // Compute chars_per_line based on available width and font.
                // Measure the actual per-glyph advance width by laying out a
                // long sample string and dividing total width by char count.
                // Measuring a single glyph accumulates rounding/kerning error;
                // a 20-char sample averages it out so the cursor aligns exactly.
                let font_id = egui::FontId::proportional(font_size_input);
                let approx_char_w = ctx.fonts(|f| {
                    let sample = "xxxxxxxxxxxxxxxxxxxx"; // 20 chars
                    let job = egui::text::LayoutJob::simple(
                        sample.to_owned(), font_id.clone(), WHITE, f32::INFINITY,
                    );
                    f.layout_job(job).size().x / 20.0
                }).max(1.0);
                let field_w = ui.available_width().max(0.0);
                let inner_w = (field_w - PROJECT_INPUT_PADDING * 2.0).max(1.0);
                let chars_per_line = (inner_w / approx_char_w).max(1.0) as usize;
                self.osk_state.chars_per_line = chars_per_line;
                // Update visual lines + scroll to keep cursor visible.
                self.osk_state.update_visual_scroll();

                // Dynamic field height: 1 line initially, grows up to MAX_VISIBLE_LINES.
                // Message editing: minimum 3 lines so the dictated text is readable.
                let total_vlines = self.osk_state.visual_lines().len();
                let visible_vlines = if total_vlines == 0 {
                    1
                } else {
                    cmp::min(total_vlines, MAX_VISIBLE_LINES)
                };
                let visible_vlines = if self.osk_edit_target.is_some() {
                    visible_vlines.max(3)
                } else {
                    visible_vlines
                };
                let field_h = visible_vlines as f32 * line_h;

                // Render the field.
                egui::Frame::default()
                    .fill(SECTION_FOCUS_BG)
                    .stroke(egui::Stroke::new(
                        if self.osk_state.is_editing() {
                            2.5
                        } else {
                            2.0
                        },
                        if self.osk_state.is_editing() {
                            ACCENT
                        } else {
                            ACCENT_YELLOW
                        },
                    ))
                    .rounding(egui::Rounding::same(PROJECT_INPUT_ROUNDING))
                    .inner_margin(egui::Margin::same(PROJECT_INPUT_PADDING))
                    .show(ui, |ui| {
                        // Don't set min_width inside frame — frame already handles margins.
                        // Instead use allocate_ui with the correct size.
                        ui.set_height(field_h);

                        let visual_lines = self.osk_state.visual_lines();
                        let scroll = self.osk_state.scroll_line;
                        let end = (scroll + MAX_VISIBLE_LINES).min(visual_lines.len());
                        let visible_slice = &visual_lines[scroll..end];

                        // Cursor rendering in edit mode.
                        let editing = self.osk_state.is_editing();
                        let (cursor_vline, cursor_vcol) = if editing {
                            crate::on_screen_keyboard::OskState::char_to_visual(
                                self.osk_state.cursor_pos(),
                                self.osk_state.text(),
                                self.osk_state.chars_per_line,
                            )
                        } else {
                            (0, 0)
                        };

                        // Allocate each row within the frame's content area.
                        let row_width = ui.available_width();
                        for (vline_offset, line_text) in visible_slice.iter().enumerate() {
                            let actual_line_idx = scroll + vline_offset;
                            let is_cursor_line = editing && actual_line_idx == cursor_vline;

                            // Allocate a row.
                            let (row_rect, _resp) = ui.allocate_exact_size(
                                egui::vec2(row_width, line_h),
                                egui::Sense::hover(),
                            );

                            if is_cursor_line {
                                // Draw cursor as a vertical bar at char position.
                                // Measure the exact pixel width of the text prefix
                                // before the cursor — proportional fonts have
                                // per-glyph advance widths that differ, so
                                // cursor_vcol * avg_width drifts over distance.
                                let prefix: String = line_text.chars().take(cursor_vcol).collect();
                                let prefix_w = if prefix.is_empty() {
                                    0.0
                                } else {
                                    ctx.fonts(|f| {
                                        let job = egui::text::LayoutJob::simple(
                                            prefix, font_id.clone(), WHITE, f32::INFINITY,
                                        );
                                        f.layout_job(job).size().x
                                    })
                                };
                                let char_x = row_rect.min.x + prefix_w;
                                // Blink: toggle every 0.5s.
                                let blink = ((ctx.input(|i| i.time) * 2.0) as usize) % 2 == 0;
                                if blink {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::pos2(char_x, row_rect.min.y + 2.0),
                                            egui::pos2(char_x + 3.0, row_rect.max.y - 2.0),
                                        ),
                                        egui::Rounding::same(1.0),
                                        ACCENT,
                                    );
                                }
                            }

                            // Draw the line text.
                            if !line_text.is_empty() {
                                ui.painter().text(
                                    egui::pos2(row_rect.min.x, row_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    line_text,
                                    egui::FontId::proportional(font_size_input),
                                    WHITE,
                                );
                            }
                        }

                        // Placeholder when empty.
                        if self.osk_state.text().is_empty() {
                            let rect = ui.min_rect();
                            ui.painter().text(
                                egui::pos2(rect.min.x, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                if self.osk_edit_target.is_some() {
                                    "(edit with keyboard below)"
                                } else if editing {
                                    "(edit empty text)"
                                } else {
                                    "(type path with keyboard below)"
                                },
                                egui::FontId::proportional(font_size_input * 0.7),
                                DIM,
                            );
                        }

                        // Scroll indicator (if there are more lines above or below).
                        if scroll > 0 {
                            let rect = ui.min_rect();
                            ui.painter().text(
                                egui::pos2(rect.max.x - 8.0, rect.min.y + 4.0),
                                egui::Align2::RIGHT_TOP,
                                "▲",
                                egui::FontId::proportional(10.0),
                                DIM,
                            );
                        }
                        if scroll + MAX_VISIBLE_LINES < visual_lines.len() {
                            let rect = ui.min_rect();
                            ui.painter().text(
                                egui::pos2(rect.max.x - 8.0, rect.max.y - 4.0),
                                egui::Align2::RIGHT_BOTTOM,
                                "▼",
                                egui::FontId::proportional(10.0),
                                DIM,
                            );
                        }
                    });

                ui.add_space(8.0);

                // ── On-screen keyboard grid ──────────────────────────────────
                // Dim the keyboard when in edit mode (it's inactive).
                let layout = self.osk_state.lang().layout();
                let spacing = 2.0;
                let cols = layout[0].len();
                // Account for spacing between cells
                let total_spacing = (cols - 1) as f32 * spacing;
                let cell_w = (ui.available_width() - total_spacing) / cols as f32;
                let avail_h = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                let usable_h = (avail_h - 40.0).max(0.0);
                let cell_h = (usable_h / KEYBOARD_ROWS as f32).min(64.0).max(32.0);

                let now = ctx.input(|i| i.time);
                let a_elapsed = self.osk_state.a_elapsed(now);
                let a_will_upper = a_elapsed
                    .map(|e| e >= crate::on_screen_keyboard::LONG_PRESS_THRESHOLD)
                    .unwrap_or(false);
                let dim_keyboard = editing;

                let available_width = ui.available_width();
                for (row_idx, row_chars) in layout.iter().enumerate() {
                    // Allocate full width for each row to prevent right-side gap
                    ui.allocate_ui(egui::vec2(available_width, cell_h + spacing), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (col_idx, &ch) in row_chars.iter().enumerate() {
                                let is_cursor = !editing
                                    && self.osk_state.row == row_idx
                                    && self.osk_state.col == col_idx;

                                let in_long_press = is_cursor && a_will_upper;

                                let fill = if dim_keyboard {
                                    SECTION_BG // dim fill when in edit mode
                                } else if in_long_press {
                                    ACCENT_YELLOW.linear_multiply(0.35)
                                } else if is_cursor {
                                    SECTION_FOCUS_BG
                                } else {
                                    SECTION_BG
                                };
                                let stroke_col = if dim_keyboard {
                                    DIM.linear_multiply(0.5)
                                } else if in_long_press {
                                    ACCENT_YELLOW
                                } else if is_cursor {
                                    ACCENT_YELLOW
                                } else {
                                    DIM
                                };
                                let stroke_w = if is_cursor {
                                    KEYBOARD_CELL_BORDER_W_FOCUS
                                } else {
                                    KEYBOARD_CELL_BORDER_W
                                };

                                let cell_frame = egui::Frame::default()
                                    .fill(fill)
                                    .stroke(egui::Stroke::new(stroke_w, stroke_col))
                                    .rounding(egui::Rounding::same(KEYBOARD_CELL_ROUNDING));

                                cell_frame.show(ui, |ui| {
                                    // Set exact width and height for the cell content
                                    ui.set_width(cell_w);
                                    ui.set_height(cell_h);

                                    let (label, is_special) = match ch {
                                        BACKSPACE => ("DEL", true),
                                        CLEAR => ("CLR", true),
                                        LANG_TOGGLE => (self.osk_state.lang().label(), true),
                                        NEWLINE => ("NL", true),
                                        ' ' => ("spc", true),
                                        '~' => ("~", true),
                                        _ => (&ch.to_string() as &str, false),
                                    };

                                    let display_label = if is_cursor && a_will_upper && !is_special
                                    {
                                        ch.to_uppercase().to_string()
                                    } else {
                                        label.to_string()
                                    };

                                    let font_size = if is_special {
                                        FONTS.ui.dim_size()
                                    } else {
                                        FONTS.ui.main_size()
                                    };
                                    let text_col = if dim_keyboard {
                                        MUTED
                                    } else if is_cursor {
                                        ACCENT
                                    } else {
                                        WHITE
                                    };

                                    // Center text in the cell
                                    ui.with_layout(
                                        egui::Layout::centered_and_justified(
                                            egui::Direction::TopDown,
                                        ),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(&display_label)
                                                    .color(text_col)
                                                    .font(egui::FontId::proportional(font_size)),
                                            );
                                        },
                                    );
                                });
                            }
                        }); // ui.horizontal
                    }); // ui.allocate_ui
                    ui.add_space(2.0);
                }

                // ── Bottom hint bar ─────────────────────────────────────────
                let remaining = ui.available_height() - HINT_BAR_RESERVED;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                let hint = if editing {
                    hint_keyboard_edit()
                } else {
                    hint_keyboard_normal()
                };
                HintBar::show_from_slice(ui, &hint);
            });
    }

    /// Draw the text/voice input screen (opened from SessionView via [A] Text).
    ///
    /// This is a modernised version of the old VoiceInput screen, matching
    /// the current app style (ScreenHeader, frame_panel, HintBar).
    ///
    /// - On Anbernic: voice input via STT engine (press A to record).
    /// - On Mac: keyboard text input (TextEdit multiline).
    /// - Submit (X) sends the text via PI RPC (smart: prompt or follow_up).
    fn draw_text_input(&mut self, ctx: &egui::Context) {
        let use_voice = self.voice_is_usable_text_input();

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                let content_h = ui.available_height() - HINT_BAR_RESERVED;

                ui.allocate_ui(
                    egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                    |ui| {
                        if use_voice {
                            // ── Voice input (Anbernic) ──
                            ScreenHeader::new("✎ Voice Input")
                                .trailing_text("Follow-up", ACCENT_PURPLE)
                                .draw(ui, &self.rpc);
                            ui.add_space(VOICE_TEXT_PADDING);
                            if let Some(ref mut vi) = self.text_input {
                                vi.draw(ui);
                            }
                        } else {
                            // ── Text input fallback (Mac) ──
                            ScreenHeader::new("✎ Text Input")
                                .trailing_text("Follow-up", ACCENT_PURPLE)
                                .draw(ui, &self.rpc);
                            ui.add_space(VOICE_TEXT_PADDING);
                            draw_text_edit_fill(
                                ui,
                                &mut self.text_followup_buffer,
                                "Type your message…",
                                &mut self.text_edit_needs_focus,
                            );
                        }
                    },
                );

                // ── Bottom hint bar ─────────────────────────────────
                let buttons: Vec<HintButton> = if use_voice {
                    hint_voice()
                } else {
                    hint_text_mac()
                };
                HintBar::show_from_slice(ui, &buttons);
            });
    }

    /// Fullscreen AnswerSelector — answer a PI question (extension_ui_request).
    /// Rendering mirrors the original PI client's ask_user_question screen:
    /// question on top, options with a ❯ cursor, bold labels + muted
    /// descriptions, "Type something." sentinel row for a free-form answer.
    fn draw_answer_selector(&mut self, ctx: &egui::Context) {
        if self.answer.is_none() {
            // State lost — recover instead of drawing an empty screen.
            self.enter_session_view();
            return;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                left: PANEL_MARGIN_H,
                right: PANEL_MARGIN_H,
                top: PANEL_MARGIN_TOP,
                bottom: PANEL_MARGIN_BOTTOM,
            }))
            .show(ctx, |ui| {
                let content_h = ui.available_height() - HINT_BAR_RESERVED;
                ui.allocate_ui(
                    egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                    |ui| {
                        ScreenHeader::new("PI Question").draw(ui, &self.rpc);
                        ui.add_space(6.0);
                        if let Some(ref mut st) = self.answer {
                            st.draw_question_block(ui);
                            st.draw_content(ui);
                        }
                    },
                );

                // Push HintBar to panel bottom.
                let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }
                let buttons: Vec<HintButton> = self
                    .answer
                    .as_ref()
                    .map(|st| st.hint_buttons())
                    .unwrap_or_default();
                HintBar::show_from_slice(ui, &buttons);
            });

        // ── "Choose an answer" warning overlay (Task 06) ────────────────
        let show_warning = self
            .answer
            .as_ref()
            .map(|st| st.must_answer_warning)
            .unwrap_or(false);
        if show_warning {
            egui::Area::new(egui::Id::new("answer_must_choose"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(PANEL_BG)
                        .stroke(egui::Stroke::new(2.0, ACCENT_RED))
                        .rounding(egui::Rounding::same(DIALOG_ROUNDING))
                        .inner_margin(egui::Margin::same(DIALOG_PADDING))
                        .show(ui, |ui| {
                            ui.set_max_width(DIALOG_WIDTH_MEDIUM);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("Choose an answer")
                                        .color(ACCENT_YELLOW)
                                        .size(FONTS.ui.main_size())
                                        .strong(),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(
                                        "The agent is waiting for your answer.",
                                    )
                                    .color(MUTED)
                                    .size(FONTS.ui.dim_size()),
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new("[A]/[B] Close    [B] Cancel question")
                                        .color(DIM)
                                        .size(FONTS.ui.dim_size()),
                                );
                            });
                        });
                });
        }
    }
}

fn key_back_str() -> &'static str {
    match crate::platform::current() {
        crate::platform::Platform::Mac => "Esc",
        crate::platform::Platform::Anbernic => "B",
    }
}

/// Draw the Mac text-input field so it fills the whole available area:
/// solid black background, white text, scrollable, filling to the bottom.
///
/// Font size is controlled by `FONTS.ui.text_input` (scale × main base).
/// The TextEdit is wrapped in a ScrollArea so long text scrolls vertically
/// instead of overflowing past the HintBar.
fn draw_text_edit_fill(
    ui: &mut egui::Ui,
    buffer: &mut Option<String>,
    hint: &str,
    needs_focus: &mut bool,
) {
    let avail_h = ui.available_height().max(1.0);
    let font_size = FONTS.msg.text_input_size();
    let font_id = egui::FontId::new(
        font_size,
        egui::FontFamily::Name(FONTS.msg.regular.family.into()),
    );

    // Use egui's REAL row height (not an approximation like font_size * 1.4)
    // so that desired_rows maps to the exact pixel height egui will allocate.
    // TextEdit also adds a default margin of Margin::symmetric(4.0, 2.0) = 4px
    // vertically (2 top + 2 bottom), which we subtract from the available height.
    let row_height = ui.fonts(|f| f.row_height(&font_id));
    let margin_v = 4.0; // TextEdit default vertical margin
                        // Extra top padding to prevent hint_text from being clipped at the top
                        // by the ScrollArea. The hint_text galley can be slightly taller than
                        // row_height (e.g. due to fallback font metrics for characters like '…'),
                        // causing the top pixels to extend above the visible area. After typing
                        // the first character the actual text galley replaces the hint and the
                        // layout stabilises — this padding ensures it starts correctly.
    let top_pad = 2.0;
    let avail_for_rows = (avail_h - top_pad).max(row_height);
    let rows = (((avail_for_rows - margin_v) / row_height).floor() as usize).max(1);

    // egui 0.29's TextEdit has no per-widget background setter, so drive
    // it through the visuals: `extreme_bg_color` is the deep background
    // of an active text field, and the widget fills come from the
    // inactive/active/hovered `bg_fill` / `weak_bg_fill`. Pin them all to
    // black so the field reads as a solid console input.
    ui.visuals_mut().extreme_bg_color = TEXT_INPUT_BG;
    ui.visuals_mut().widgets.inactive.bg_fill = TEXT_INPUT_BG;
    ui.visuals_mut().widgets.inactive.weak_bg_fill = TEXT_INPUT_BG;
    ui.visuals_mut().widgets.active.bg_fill = TEXT_INPUT_BG;
    ui.visuals_mut().widgets.hovered.bg_fill = TEXT_INPUT_BG;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(avail_h)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(top_pad);
            if let Some(text) = buffer.as_mut() {
                let id = egui::Id::new("text_edit_fill");
                let response = egui::TextEdit::multiline(text)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .font(font_id)
                    .text_color(WHITE)
                    .id(id)
                    .show(ui);

                // Request focus on first frame if needed
                if *needs_focus && !ui.memory(|mem| mem.has_focus(id)) {
                    ui.memory_mut(|mem| mem.request_focus(id));
                    *needs_focus = false;
                }

                response.response
            } else {
                ui.allocate_space(egui::vec2(ui.available_width(), avail_h));
                ui.response()
            }
        });
}

/// Read menu navigation keys (up/down/yes/no) directly from egui context.
/// Used by context menus in draw_dialog which handle their own input.
/// Read menu navigation keys directly from egui context (ArrowUp/Down, Enter/Space, Escape).
/// Used by handle_dialog_keys for non-context-menu dialogs that also need menu-style input.
#[allow(dead_code)]
fn read_menu_keys(ctx: &egui::Context) -> (bool, bool, bool, bool) {
    let mut up = false;
    let mut down = false;
    let mut yes = false;
    let mut no = false;
    ctx.input(|i| {
        for ev in i.events.iter() {
            if let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } = ev
            {
                match key {
                    egui::Key::ArrowUp => up = true,
                    egui::Key::ArrowDown => down = true,
                    egui::Key::Enter | egui::Key::Space => yes = true,
                    egui::Key::Escape => no = true,
                    _ => {}
                }
            }
        }
    });
    (up, down, yes, no)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Lazy-load status images on first frame (needs egui context).
        if self.status_images.is_none() {
            self.status_images = Some(StatusImages::load(ctx));
        }

        // Poll RPC
        self.rpc.poll();

        // A PI question (extension_ui_request) may have arrived — open or
        // refresh the fullscreen AnswerSelector.
        self.maybe_open_answer_selector();

        // Restore per-project saved model after handshake completes.
        if let Some(model) = self.pending_model_restore.take() {
            if self.rpc.current_model().is_some() {
                // Handshake done — apply the saved model if it differs
                let needs_change = self
                    .rpc
                    .current_model()
                    .map(|m| m.provider != model.provider || m.model != model.model)
                    .unwrap_or(true);
                if needs_change {
                    eprintln!(
                        "[pi-link] restoring per-project model: {}",
                        model.display_name()
                    );
                    self.rpc.set_model(model);
                }
            } else {
                // Handshake not done yet — put it back for next frame
                self.pending_model_restore = Some(model);
            }
        }

        // Determine if a dialog is showing
        let showing_dialog = self.is_in_dialog();
        if showing_dialog {
            self.handle_dialog_keys(ctx);
        } else {
            self.handle_keys(ctx);
        }

        ctx.request_repaint_after(std::time::Duration::from_millis(REPAINT_INTERVAL_MS));

        // Render current mode
        match &self.mode {
            Mode::Dashboard => {
                let _ = self.dashboard.draw(ctx, &self.rpc);
            }
            Mode::ProviderSelector => {
                self.draw_provider_selector(ctx);
            }
            Mode::ModelSelector => {
                self.draw_model_selector(ctx);
            }
            Mode::SessionsView => {
                // Render the sessions view
                SessionsView::draw(&mut self.sessions_list, ctx, &self.rpc);
            }
            Mode::SessionView => {
                self.draw_session_view(ctx);
            }
            Mode::ProjectSelector => {
                self.draw_project_selector(ctx);
            }
            Mode::KeyboardInput => {
                self.draw_keyboard_input(ctx);
            }
            Mode::TextInput => {
                self.draw_text_input(ctx);
            }
            Mode::AnswerSelector => {
                self.draw_answer_selector(ctx);
            }
            Mode::NewSession => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin {
                        left: PANEL_MARGIN_H,
                        right: PANEL_MARGIN_H,
                        top: PANEL_MARGIN_TOP,
                        bottom: PANEL_MARGIN_BOTTOM,
                    }))
                    .show(ctx, |ui| {
                        // Determine if VoiceInput is usable (STT loaded)
                        // or if we need to fall back to text input.
                        let use_voice = self.voice_is_usable();

                        // Reserve space for hint bar at bottom
                        let content_h = ui.available_height() - HINT_BAR_RESERVED;

                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                            |ui| {
                                if use_voice {
                                    // ScreenHeader pushes VoiceInput down so the
                                    // status line and text area don't overlap the
                                    // top of the screen (Anbernic has no keyboard,
                                    // so voice is the only input path here).
                                    ScreenHeader::new("✎ Voice Input").draw(ui, &self.rpc);
                                    ui.add_space(VOICE_TEXT_PADDING);
                                    if let Some(ref mut vi) = self.new_session_input {
                                        vi.update_engine();
                                        vi.draw(ui);
                                    }
                                } else {
                                    // ── Text input fallback (Mac, or STT failed) ──
                                    ScreenHeader::new("✎ Text Input").draw(ui, &self.rpc);
                                    ui.add_space(VOICE_TEXT_PADDING);
                                    draw_text_edit_fill(
                                        ui,
                                        &mut self.text_input_buffer,
                                        "Type your prompt here…",
                                        &mut self.text_edit_needs_focus,
                                    );
                                }
                            },
                        );

                        // ── Bottom hint bar ─────────────────────────────
                        let buttons: Vec<HintButton> = if use_voice {
                            hint_voice()
                        } else {
                            hint_text_mac()
                        };
                        HintBar::show_from_slice(ui, &buttons);
                    });
            }
        }

        // Draw dialog overlay last
        if showing_dialog {
            self.draw_dialog(ctx);
        }
    }
}

// ── Loading UI helpers ─────────────────────────────────────────────────────

/// Return the current spinner character based on animation time.
fn animate_spinner(ctx: &egui::Context, glyphs: &[char], fps: f64) -> char {
    let t = ctx.input(|i| i.time);
    let idx = (t * fps) as usize % glyphs.len();
    glyphs[idx]
}

/// Draw a centered loading area with a title and an animated spinner character.
///
/// Layout:
/// ```text
///
///       <title>
///          <spinner>          ← large, accent-coloured
///
/// ```
fn draw_loading_area(ui: &mut egui::Ui, content_h: f32, title: &str, spinner: char) {
    ui.allocate_ui(
        egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
        |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                // Push content down so the block sits roughly in the middle.
                ui.add_space(content_h / 4.0);

                // Title text
                ui.label(
                    egui::RichText::new(title)
                        .color(ACCENT_YELLOW)
                        .size(FONTS.ui.main_size())
                        .strong(),
                );

                ui.add_space(12.0);

                // Animated spinner character
                ui.label(
                    egui::RichText::new(spinner)
                        .color(WHITE)
                        .size(FONTS.ui.main_size() * 2.0)
                        .strong(),
                );
            });
        },
    );
}

// ── Message rendering with per-role styling + markdown ──────────────────

/// Render a single message with role-based styling.
///
/// - **User**: cyan color, `>` prefix
/// - **Assistant**: white color, rendered as markdown
/// - **ToolResult**: muted color, `[tool:]` prefix (first 200 chars)
/// - **System**: muted color, small text, italic
fn render_message(
    ui: &mut egui::Ui,
    msg: &crate::session::Message,
    _ctx: &egui::Context,
    wrap_width: f32,
    msg_idx: usize,
) {
    use crate::session::MessageRole;

    /// Build a wrap-safe LayoutJob for plain (non-markdown) message text.
    ///
    /// CRITICAL: every text path in the session view MUST render through a
    /// LayoutJob with `break_anywhere: true` and an explicit `max_width`.
    /// A plain `ui.label(RichText)` uses word-wrap with break_anywhere=false,
    /// so a single unbreakable "word" (file path, URL, panic location like
    /// `/Users/…/fonts.rs:631:40:`) produces a galley WIDER than max_rect.
    /// egui then right-aligns the oversized widget so its right edge touches
    /// max_rect.right(), pushing its LEFT edge past the cyan border, and —
    /// worst of all — `Region::expand_to_include_rect` unions max_rect with
    /// the overflow, permanently shifting max_rect.min.x (and the cursor of
    /// every FOLLOWING message) to the left.
    fn plain_job(
        text: String,
        font_id: egui::FontId,
        color: egui::Color32,
        italics: bool,
        wrap_width: f32,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::single_section(
            text,
            egui::text::TextFormat {
                font_id,
                color,
                italics,
                background: egui::Color32::TRANSPARENT,
                underline: egui::Stroke::NONE,
                strikethrough: egui::Stroke::NONE,
                ..Default::default()
            },
        );
        job.wrap.max_width = wrap_width.max(0.0);
        job.wrap.break_anywhere = true;
        job.wrap.max_rows = usize::MAX;
        job.wrap.overflow_character = Some('…');
        job
    }

    match msg.role {
        MessageRole::User => {
            // Single LayoutJob: "❯ " prefix section + content section.
            // (Previously horizontal_wrapped + plain labels — see plain_job docs
            // for why that caused the persistent left-shift bug.)
            //
            // Wrapped in a bluish frame so user messages stand out from
            // assistant/system output.
            let pad = 6.0;
            let inner_w = (wrap_width - 2.0 * pad).max(0.0);
            let mut job = egui::text::LayoutJob::default();
            job.text = format!(" {}", msg.content);
            job.sections = vec![
                egui::text::LayoutSection {
                    leading_space: 0.0,
                    byte_range: 0..1, // the " " prefix (1 byte, ASCII space)
                    format: egui::text::TextFormat {
                        font_id: FONTS.msg.regular.font_id(FONTS.msg.user),
                        color: ACCENT,
                        ..Default::default()
                    },
                },
                egui::text::LayoutSection {
                    leading_space: 0.0,
                    byte_range: 1..job.text.len(),
                    format: egui::text::TextFormat {
                        font_id: FONTS.msg.regular.font_id(FONTS.msg.user),
                        color: WHITE,
                        ..Default::default()
                    },
                },
            ];
            job.wrap.max_width = inner_w.max(0.0);
            job.wrap.break_anywhere = true;
            job.wrap.max_rows = usize::MAX;
            job.wrap.overflow_character = Some('…');
            let frame = egui::Frame::default()
                .fill(USER_MSG_BG)
                .stroke(egui::Stroke::new(1.0, ACCENT))
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(pad));
            frame.show(ui, |ui| {
                ui.set_width(inner_w);
                ui.label(job);
            });
        }
        MessageRole::Assistant => {
            render_markdown(ui, &msg.content, wrap_width, msg_idx);
        }
        MessageRole::ToolResult => {
            // Tool output: full text, no truncation. Monospace in a frame.
            // Diff-like output gets a green-tinted border for visibility.
            let pad = 6.0;
            let inner_w = (wrap_width - 2.0 * pad).max(0.0);
            let is_diff = msg.content.contains("@@ ")
                || msg.content.contains("--- a/")
                || msg.content.contains("+++ b/")
                || msg.content.starts_with("diff --git");
            let (fill, stroke_col, text_col) = if is_diff {
                (
                    egui::Color32::from_rgb(20, 35, 28), // dark green tint
                    ACCENT_GREEN,
                    ACCENT_GREEN,
                )
            } else {
                (PANEL_BG, DIM, MUTED)
            };
            let frame = egui::Frame::default()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, stroke_col))
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(pad));
            frame.show(ui, |ui| {
                ui.set_width(inner_w);
                ui.label(plain_job(
                    msg.content.clone(),
                    egui::FontId::new(
                        FONTS.msg.mono.size(FONTS.msg.tool_result),
                        egui::FontFamily::Monospace,
                    ),
                    text_col,
                    false,
                    inner_w,
                ));
            });
        }

        MessageRole::System => {
            // Tool call markers (⚙) get a highlighted frame; the tool-name
            // prefix is yellow, the arguments stay cyan. Other system
            // messages (connected, compacting) stay subtle.
            if msg.content.starts_with("\u{2699}") {
                let pad = 6.0;
                let inner_w = (wrap_width - 2.0 * pad).max(0.0);
                // Split into prefix ("⚙ toolname") and the rest (args summary).
                // The content is built as `format!("⚙ {}{}", tool_name, args_summary)`
                // so the args part begins right after the tool name.
                let prefix_end = msg
                    .content
                    .char_indices()
                    .nth(2) // skip ⚙ and the space
                    .and_then(|(i, _)| {
                        // find end of the tool name (first whitespace after it)
                        msg.content[i..]
                            .find(char::is_whitespace)
                            .map(|off| i + off)
                    })
                    .unwrap_or(msg.content.len());
                let mut job = egui::text::LayoutJob::default();
                job.text = msg.content.clone();
                job.sections = vec![
                    egui::text::LayoutSection {
                        leading_space: 0.0,
                        byte_range: 0..prefix_end,
                        format: egui::text::TextFormat {
                            font_id: FONTS.msg.regular.font_id(FONTS.msg.system),
                            color: ACCENT_YELLOW,
                            ..Default::default()
                        },
                    },
                    egui::text::LayoutSection {
                        leading_space: 0.0,
                        byte_range: prefix_end..job.text.len(),
                        format: egui::text::TextFormat {
                            font_id: FONTS.msg.regular.font_id(FONTS.msg.system),
                            color: ACCENT,
                            ..Default::default()
                        },
                    },
                ];
                job.wrap.max_width = inner_w.max(0.0);
                job.wrap.break_anywhere = true;
                job.wrap.max_rows = usize::MAX;
                job.wrap.overflow_character = Some('…');
                let frame = egui::Frame::default()
                    .fill(PANEL_BG)
                    .stroke(egui::Stroke::new(1.0, ACCENT))
                    .rounding(egui::Rounding::same(4.0))
                    .inner_margin(egui::Margin::same(pad));
                frame.show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.label(job);
                });
            } else {
                ui.label(plain_job(
                    msg.content.clone(),
                    FONTS.msg.regular.font_id(FONTS.msg.system),
                    MUTED,
                    true,
                    wrap_width,
                ));
            }
        }
        MessageRole::Thinking => {
            // Thinking blocks: full text, no truncation. Purple-bordered frame.
            let pad = 6.0;
            let inner_w = (wrap_width - 2.0 * pad).max(0.0);
            let frame = egui::Frame::default()
                .fill(PANEL_BG)
                .stroke(egui::Stroke::new(1.0, ACCENT_PURPLE))
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(pad));
            frame.show(ui, |ui| {
                ui.set_width(inner_w);
                ui.label(plain_job(
                    msg.content.clone(),
                    egui::FontId::new(
                        FONTS.msg.italic.size(FONTS.msg.thinking),
                        egui::FontFamily::Name(FONTS.msg.italic.family.into()),
                    ),
                    ACCENT_PURPLE,
                    false,
                    inner_w,
                ));
            });
        }
    }
}

/// Render markdown text as styled egui content using pulldown-cmark.
///
/// Uses `LayoutJob` (not per-fragment `ui.label`) so that a paragraph renders
/// as a single wrapped text block — egui can then wrap at word boundaries
/// instead of starting a new line after every inline-style change.
///
/// Style differentiation:
///   - Regular text   → WHITE, HomeVideo (proportional)
///   - **Bold**       → WHITE, HomeVideo**Bold** (real bold glyphs)
///   - *Italic*       → lighter shade (font synthesised via egui)
///   - `inline code`  → ACCENT color + monospace
///   - Headings       → ACCENT color, larger size, bold
///   - Code blocks    → full monospace block in a dark frame
///   - Lists          → bullet prefix with horizontal wrap
///   - Horizontal rules → thin dim line
///
/// Supports:
/// - Headers (# , ##, ...) — rendered larger and bold
/// - Paragraphs — separated by spacing
/// - Code blocks (``` ) — rendered in a dark box with monospace font
/// - Inline code (`code`) — rendered with accent color
/// - Bold / italic — applied through LayoutSection
/// - Lists (-, *, numbers) — rendered with bullets
/// - Tables — rendered as egui Grid with bold header row
/// - Horizontal rules
fn render_markdown(ui: &mut egui::Ui, text: &str, wrap_width: f32, msg_idx: usize) {
    use egui::{
        text::{LayoutJob, TextFormat},
        FontFamily, FontId,
    };
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);

    let parser = Parser::new_ext(text, opts);

    // ── Per-paragraph accumulator (LayoutJob) ──────────────────────
    //
    // `paragraph_text` accumulates the UTF-8 content of one paragraph.
    // Style changes push an `egui::text::LayoutSection` with the right
    // font/color/size for the bytes they introduced. When the paragraph
    // ends we render the whole job as ONE `ui.label` so egui wraps at
    // word boundaries across style changes (fixing the "line break after
    // 'Там'" bug).
    let mut paragraph_text = String::new();
    let mut sections: Vec<egui::text::LayoutSection> = Vec::new();
    let mut in_code_block = false;
    let mut code_block_text = String::new();
    let mut code_block_lang = String::new();
    let mut in_bold = false;
    let mut in_italic = false;
    let mut list_depth: u32 = 0;
    let mut paragraph_count = 0;
    // Active heading size (0 when not in a heading).
    let mut heading_size: f32 = 0.0;
    // Active heading font family (None when not in a heading).
    let mut heading_family: Option<FontFamily> = None;
    // ─ Table accumulator ──────────────────────────────────────────
    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut table_row_idx: usize = 0;
    let mut table_header_rows: usize = 0;
    // Per-table counter: every Grid MUST have a unique Id — egui Grid
    // stores column widths by Id from the previous frame, so tables
    // sharing one Id keep overwriting each other's widths forever.
    // Id includes msg_idx because render_markdown is called once per
    // message inside the same parent ui (ui.id() is identical for all).
    let mut table_count: u32 = 0;

    /// Push styled text into the accumulators. Appends to `paragraph_text`
    /// and records a `LayoutSection` for the newly-pushed byte range.
    fn md_push(
        paragraph_text: &mut String,
        sections: &mut Vec<egui::text::LayoutSection>,
        family_override: Option<&FontFamily>,
        color: egui::Color32,
        size: f32,
        text: &str,
    ) {
        let start = paragraph_text.len();
        paragraph_text.push_str(text);
        let end = paragraph_text.len();
        if start == end {
            return;
        }
        sections.push(egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: start..end,
            format: {
                let mut fmt = TextFormat::default();
                fmt.font_id = match family_override {
                    Some(family) => FontId::new(size, family.clone()),
                    None => FontId::new(
                        size,
                        FontFamily::Name(crate::theme::FONTS.msg.regular.family.into()),
                    ),
                };
                fmt.color = color;
                fmt
            },
        });
    }

    /// Flush the current paragraph as a single wrapped label.
    ///
    /// `wrap_width` is the fixed content width captured before the ScrollArea
    /// ran its children — using it instead of `ui.available_width()` prevents
    /// paragraphs from leaking past the cyan border when a wide child
    /// (ToolResult traceback, code block) stretches the ScrollArea's content
    /// and `auto_shrink(false)` makes that width persist into later frames.
    fn md_flush_paragraph(
        ui: &mut egui::Ui,
        paragraph_text: &mut String,
        sections: &mut Vec<egui::text::LayoutSection>,
        wrap_width: f32,
    ) {
        if paragraph_text.is_empty() {
            return;
        }
        let mut job = LayoutJob::default();
        job.text = std::mem::take(paragraph_text);
        job.sections = std::mem::take(sections);
        job.wrap = egui::text::TextWrapping {
            max_width: wrap_width.max(0.0),
            break_anywhere: true,
            overflow_character: Some('…'),
            max_rows: usize::MAX,
        };
        ui.label(job);
    }

    /// Build the wrapped LayoutJob for a table cell, matching paragraph styling.
    fn build_cell_job(text: &str, wrap_width: f32, bold: bool) -> LayoutJob {
        let color = WHITE;
        let size = FONTS.msg.regular.size(FONTS.msg.table);
        let family = if bold {
            FontFamily::Name(crate::theme::FONTS.msg.bold.family.into())
        } else {
            FontFamily::Name(crate::theme::FONTS.msg.regular.family.into())
        };
        let mut job = LayoutJob::default();
        job.text = text.to_string();
        job.sections = vec![egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: 0..text.len(),
            format: {
                let mut fmt = TextFormat::default();
                fmt.font_id = FontId::new(size, family);
                fmt.color = color;
                fmt
            },
        }];
        job.wrap = egui::text::TextWrapping {
            max_width: wrap_width.max(0.0),
            break_anywhere: true,
            overflow_character: Some('…'),
            max_rows: usize::MAX,
        };
        job
    }

    for event in parser {
        match event {
            // ── Block-level ─
            Event::Start(Tag::Paragraph) => {
                if paragraph_count > 0 {
                    ui.add_space(2.0);
                }
                paragraph_count += 1;
            }
            Event::End(TagEnd::Paragraph) => {
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
            }
            // ── Table events ────────────────────────────────
            Event::Start(Tag::Table(_)) => {
                // Flush any pending paragraph before table starts.
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
                in_table = true;
                table_rows.clear();
                table_row_idx = 0;
                table_header_rows = 0;
                table_count += 1;
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                // Render accumulated rows as a wrapped Grid.
                if table_header_rows == 0 && !table_rows.is_empty() {
                    table_header_rows = 1;
                }
                ui.add_space(4.0);
                let n_cols = table_rows.iter().map(|r| r.len()).max().unwrap_or(0);
                let col_gap = 12.0;
                let col_w = if n_cols > 0 {
                    (wrap_width - col_gap * (n_cols as f32 - 1.0)) / n_cols as f32
                } else {
                    wrap_width
                };
                // Each cell's Frame has inner_margin=4 (8px total padding).
                // Text max_width = col_w - 8 (the inner area of the Frame).
                let cell_text_w = (col_w - 8.0).max(40.0);
                // Wrap in a constrained-width layout to prevent Grid from
                // expanding content_width and polluting subsequent renders.
                let grid_id = ui.id().with(("md_table", msg_idx, table_count));
                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_max_width(wrap_width);
                    egui::Grid::new(grid_id)
                        .num_columns(n_cols.max(1))
                        .spacing(egui::vec2(col_gap, 4.0))
                        .max_col_width(col_w.max(60.0))
                        .show(ui, |ui| {
                            for (ri, row) in table_rows.iter().enumerate() {
                                let bold = ri < table_header_rows;
                                // Zebra striping: header — cyan-tinted dark,
                                // data rows alternate PANEL_BG / slightly darker.
                                let fill = if bold {
                                    egui::Color32::from_rgb(24, 44, 56)
                                } else if ri % 2 == 0 {
                                    PANEL_BG
                                } else {
                                    egui::Color32::from_rgb(20, 23, 32)
                                };
                                // First pass: lay out every cell in the row to
                                // find the tallest galley — frames must stretch
                                // to ROW height, not to their own content.
                                let galleys: Vec<_> = row
                                    .iter()
                                    .map(|cell| {
                                        let job = build_cell_job(cell, cell_text_w, bold);
                                        // Galley (not Label): egui 0.29 Label
                                        // overwrites job.wrap.max_width with the
                                        // cell's huge available width.
                                        ui.fonts(|fonts| fonts.layout_job(job))
                                    })
                                    .collect();
                                let row_h =
                                    galleys.iter().map(|g| g.size().y).fold(0.0_f32, f32::max);
                                for galley in &galleys {
                                    // Frame per cell (not a widget inside Grid,
                                    // so it can't shift columns): thin border +
                                    // zebra fill + inner padding.
                                    // Frame outer = col_w, inner = col_w - 8 (margin 4*2).
                                    egui::Frame::default()
                                        .fill(fill)
                                        .stroke(egui::Stroke::new(1.0, DIM))
                                        .rounding(egui::Rounding::same(2.0))
                                        .inner_margin(egui::Margin::same(4.0))
                                        .show(ui, |ui| {
                                            // Set inner width so Frame outer = col_w
                                            // (inner + 2*margin = col_w - 8 + 8 = col_w).
                                            ui.set_width(cell_text_w);
                                            ui.set_min_height(row_h);
                                            ui.add(egui::Label::new(galley.clone()));
                                        });
                                }
                                ui.end_row();
                            }
                        });
                });
                ui.add_space(4.0);
            }
            Event::Start(Tag::TableHead) => {
                // TableHead wraps header TableRow(s); rows are pushed by TableRows.
            }
            Event::End(TagEnd::TableHead) => {
                table_header_rows = table_rows.len();
            }
            Event::Start(Tag::TableRow) => {
                table_rows.push(Vec::new());
                table_row_idx = table_rows.len() - 1;
            }
            Event::End(TagEnd::TableRow) => {}
            Event::Start(Tag::TableCell) => {
                // pulldown-cmark 0.12: TableHead emits TableCell directly
                // (no TableRow wrapper), so ensure a row exists.
                if table_rows.is_empty() || table_row_idx >= table_rows.len() {
                    table_rows.push(Vec::new());
                    table_row_idx = table_rows.len() - 1;
                }
                table_rows[table_row_idx].push(String::new());
            }
            Event::End(TagEnd::TableCell) => {}
            Event::Start(Tag::Heading { level, .. }) => {
                if paragraph_count > 0 {
                    ui.add_space(6.0);
                }
                paragraph_count += 1;
                heading_size = match level {
                    pulldown_cmark::HeadingLevel::H1 => {
                        FONTS.msg.heading.size(FONTS.msg.heading_h1)
                    }
                    pulldown_cmark::HeadingLevel::H2 => {
                        FONTS.msg.heading.size(FONTS.msg.heading_h2)
                    }
                    pulldown_cmark::HeadingLevel::H3 => {
                        FONTS.msg.heading.size(FONTS.msg.heading_h3)
                    }
                    _ => FONTS.msg.body_size(),
                };
                heading_family = Some(FontFamily::Name(FONTS.msg.heading.family.into()));
            }
            Event::End(TagEnd::Heading(_)) => {
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
                heading_size = 0.0;
                heading_family = None;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                code_block_text.clear();
                code_block_lang = match kind {
                    CodeBlockKind::Fenced(lang) => lang.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                ui.add_space(2.0);
                if !code_block_lang.is_empty() {
                    ui.label(
                        egui::RichText::new(&code_block_lang)
                            .color(ACCENT)
                            .size(FONTS.ui.dim_size())
                            .strong(),
                    );
                }
                let code_frame = egui::Frame::default()
                    .fill(PANEL_BG)
                    .stroke(egui::Stroke::new(1.0, DIM))
                    .rounding(egui::Rounding::same(4.0))
                    .inner_margin(egui::Margin::same(6.0));
                code_frame.show(ui, |ui| {
                    // LayoutJob (not plain label): long code tokens (paths,
                    // URLs) must break inside the border — same overflow /
                    // max_rect-pollution hazard as message text.
                    let mut job = egui::text::LayoutJob::single_section(
                        code_block_text.clone(),
                        egui::text::TextFormat {
                            font_id: egui::FontId::new(
                                FONTS.msg.mono.size(FONTS.msg.code),
                                egui::FontFamily::Monospace,
                            ),
                            color: WHITE,
                            background: egui::Color32::TRANSPARENT,
                            italics: false,
                            underline: egui::Stroke::NONE,
                            strikethrough: egui::Stroke::NONE,
                            ..Default::default()
                        },
                    );
                    // Frame eats inner_margin (6+6) + stroke (~2): shrink wrap
                    // width so the galley never exceeds the visible box.
                    job.wrap.max_width = (wrap_width - 14.0).max(0.0);
                    job.wrap.break_anywhere = true;
                    job.wrap.max_rows = usize::MAX;
                    job.wrap.overflow_character = Some('…');
                    ui.label(job);
                });
                ui.add_space(2.0);
            }
            Event::Start(Tag::List(_)) => {
                list_depth += 1;
                ui.add_space(2.0);
            }
            Event::End(TagEnd::List(_)) => {
                list_depth = list_depth.saturating_sub(1);
            }
            Event::Start(Tag::Item) => {
                // Flush anything accumulated before this item.
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
                ui.add_space(2.0);
                let indent = (list_depth.saturating_sub(1) as f32) * 8.0;
                let bullet = if list_depth > 1 { "– " } else { "• " };
                // Prefix the bullet directly into paragraph_text so the
                // bullet and item body render in ONE LayoutJob — avoids the
                // stray newline between "• " and the item text.
                let prefix = format!("{}{}", " ".repeat(indent as usize), bullet);
                md_push(
                    &mut paragraph_text,
                    &mut sections,
                    None,
                    DIM,
                    FONTS.msg.body_size(),
                    &prefix,
                );
            }
            Event::End(TagEnd::Item) => {
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
            }

            // ── Inline ──
            Event::Text(t) => {
                if in_code_block {
                    code_block_text.push_str(&t);
                } else if in_table {
                    if table_row_idx < table_rows.len() {
                        if let Some(cell) = table_rows[table_row_idx].last_mut() {
                            cell.push_str(&t);
                        }
                    }
                } else {
                    let color = if heading_size > 0.0 {
                        ACCENT
                    } else if in_italic && !in_bold {
                        // Font has no italic variant — lighter shade.
                        egui::Color32::from_rgb(200, 215, 235)
                    } else {
                        WHITE
                    };
                    let size = if heading_size > 0.0 {
                        heading_size
                    } else if in_bold {
                        FONTS.msg.bold.size(FONTS.msg.inline_bold)
                    } else {
                        FONTS.msg.body_size()
                    };
                    let family: Option<&FontFamily> = if in_bold {
                        Some(&FontFamily::Name(
                            crate::theme::FONTS.msg.bold.family.into(),
                        ))
                    } else if in_italic && !in_bold {
                        Some(&FontFamily::Name(
                            crate::theme::FONTS.msg.italic.family.into(),
                        ))
                    } else if heading_size > 0.0 {
                        heading_family.as_ref()
                    } else {
                        None
                    };
                    md_push(&mut paragraph_text, &mut sections, family, color, size, &t);
                }
            }
            Event::Code(code) => {
                // Inline code: embed into the same LayoutJob paragraph.
                if in_code_block {
                    code_block_text.push_str(&format!("`{}`", code));
                } else if in_table {
                    if table_row_idx < table_rows.len() {
                        if let Some(cell) = table_rows[table_row_idx].last_mut() {
                            cell.push_str(&format!(" {} ", code));
                        }
                    }
                } else {
                    let display = format!(" {} ", code);
                    md_push(
                        &mut paragraph_text,
                        &mut sections,
                        Some(&FontFamily::Monospace),
                        ACCENT,
                        FONTS.msg.mono.size(FONTS.msg.inline_code),
                        &display,
                    );
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if in_code_block {
                    code_block_text.push('\n');
                } else if in_table {
                    // Newline inside table cell — preserve as space.
                    if table_row_idx < table_rows.len() {
                        if let Some(cell) = table_rows[table_row_idx].last_mut() {
                            cell.push(' ');
                        }
                    }
                } else {
                    // SoftBreak → space; LayoutJob wraps at word boundaries.
                    let size = if heading_size > 0.0 {
                        heading_size
                    } else if in_bold {
                        FONTS.msg.bold.size(FONTS.msg.inline_bold)
                    } else {
                        FONTS.msg.body_size()
                    };
                    let family: Option<&FontFamily> = if in_bold {
                        Some(&FontFamily::Name(
                            crate::theme::FONTS.msg.bold.family.into(),
                        ))
                    } else if in_italic && !in_bold {
                        Some(&FontFamily::Name(
                            crate::theme::FONTS.msg.italic.family.into(),
                        ))
                    } else if heading_size > 0.0 {
                        heading_family.as_ref()
                    } else {
                        None
                    };
                    md_push(&mut paragraph_text, &mut sections, family, WHITE, size, " ");
                }
            }
            Event::Start(Tag::Strong) => {
                in_bold = true;
            }
            Event::End(TagEnd::Strong) => {
                in_bold = false;
            }
            Event::Start(Tag::Emphasis) => {
                in_italic = true;
            }
            Event::End(TagEnd::Emphasis) => {
                in_italic = false;
            }
            Event::Start(Tag::Strikethrough) => {}
            Event::End(TagEnd::Strikethrough) => {}
            Event::Rule => {
                md_flush_paragraph(ui, &mut paragraph_text, &mut sections, wrap_width);
                ui.add_space(4.0);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, DIM));
                ui.add_space(4.0);
            }
            _ => {}
        }
    }
}

/// Style state for markdown rendering.
#[derive(Clone)]
struct MdStyle {
    size: f32,
    color: egui::Color32,
}

impl Default for MdStyle {
    fn default() -> Self {
        Self {
            size: FONTS.msg.body_size(),
            color: WHITE,
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        kill_stt_server();
    }
}

/// Should auto-scroll re-engage after this frame?
///
/// Mirrors the check in `draw_session_view`: egui clamps the ScrollArea
/// offset to the real content size, so "the user is at the bottom" equals
/// `new_offset >= max_offset`. A 1px tolerance absorbs float rounding in
/// content-size measurement.
fn should_reengage_auto_scroll(new_offset: f32, content_h: f32, viewport_h: f32) -> bool {
    let max_offset = (content_h - viewport_h).max(0.0);
    new_offset >= max_offset - 1.0
}

#[cfg(test)]
mod message_rendering_tests {
    use super::*;
    #[test]
    fn test_md_style_default() {
        let s = MdStyle::default();
        assert_eq!(s.size, FONTS.msg.body_size());
    }

    #[test]
    fn test_should_reengage_auto_scroll() {
        // Mirrors draw_session_view's re-engage condition: once the user
        // scrolls (↓/PageDown/wheel) back to the bottom, auto-scroll must
        // follow streaming output again.
        let content = 1000.0;
        let viewport = 400.0;
        let max = content - viewport; // 600.0
        // At the bottom (exactly clamped) → re-engage.
        assert!(should_reengage_auto_scroll(max, content, viewport));
        // Within 1px tolerance → re-engage (float rounding guard).
        assert!(should_reengage_auto_scroll(max - 0.5, content, viewport));
        // One line above the bottom → stay unpinned.
        assert!(!should_reengage_auto_scroll(max - 18.0, content, viewport));
        // Near the top → stay unpinned.
        assert!(!should_reengage_auto_scroll(0.0, content, viewport));
        // Content smaller than viewport → max_offset = 0, always pinned.
        assert!(should_reengage_auto_scroll(0.0, 300.0, 400.0));
        // Degenerate zero content → pinned.
        assert!(should_reengage_auto_scroll(0.0, 0.0, 400.0));
    }
}
