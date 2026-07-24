// PI Link — App state machine with mode management.
//
// Modes:
//   Dashboard — main hub with focusable sections
//   NewSession — voice input for new prompt, draft support
//   SessionView — full-screen session log viewer
//   ModelSelector — scrollable model list
//   (future: AnswerSelector — answer choices from PI)

use eframe::egui;
use std::time::Instant;

use crate::dashboard::{Dashboard, DashboardSection};
use crate::hint_bar::{HintBar, HintButton,
    HINT_SELECT_BACK, HINT_VOICE, HINT_TEXT, hint_scroll_back};
use crate::session::PiRpcClient;
use crate::stt::SttPhase;
use crate::voice_input::VoiceInput;
use crate::theme::*;

// ── Warmup period ───────────────────────────────────────────────────
/// Ignore keyboard input during the first 3 seconds after startup.
const WARMUP_SECS: f32 = 3.0;

// ── Dialog dimensions ─────────────────────────────────────────────
/// Width of the "clear input" confirmation dialog.
const DIALOG_WIDTH_CLEAR: f32 = 360.0;
/// Width of the "save draft" confirmation dialog.
const DIALOG_WIDTH_DRAFT: f32 = 380.0;

// ── Mode enum ───────────────────────────────────────────────────────────

pub enum Mode {
    Dashboard,
    NewSession,
    SessionView,
    ModelSelector { selected: usize },
}

// ── Dialogs ─────────────────────────────────────────────────────────────

enum Dialog {
    None,
    ClearConfirm { target: ClearTarget },
    ExitSaveDraft,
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
    /// Draft text (saved when exiting NewSession with unsent text).
    draft: Option<String>,
    /// Scroll position for session view (page offset in messages).
    session_scroll: usize,
    /// Model selector cursor position.
    model_cursor: usize,
    /// Current dialog overlay.
    dialog: Dialog,
}

impl App {
    pub fn new() -> Self {
        Self {
            born: Instant::now(),
            mode: Mode::Dashboard,
            dashboard: Dashboard::new(),
            rpc: PiRpcClient::new(),
            new_session_input: None,
            text_input_buffer: None,
            draft: None,
            session_scroll: 0,
            model_cursor: 0,
            dialog: Dialog::None,
        }
    }

    /// Check if warmup period has elapsed (ignore keys during warmup).
    fn warmed_up(&self) -> bool {
        self.born.elapsed().as_secs_f32() >= WARMUP_SECS
    }

    fn is_in_dialog(&self) -> bool {
        !matches!(self.dialog, Dialog::None)
    }

    // ── key dispatch ────────────────────────────────────────────────────

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if !self.warmed_up() { return; }
        if self.is_in_dialog() { return; } // dialogs handled separately

        let mut toggle = false;
        let mut up = false;
        let mut down = false;
        let mut clear = false;
        let mut submit = false;
        let mut back = false;

        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                    match key {
                        egui::Key::Enter | egui::Key::Space => toggle = true,
                        egui::Key::Escape | egui::Key::Q => back = true,
                        egui::Key::ArrowUp => up = true,
                        egui::Key::ArrowDown => down = true,
                        egui::Key::Backspace | egui::Key::Y => clear = true,
                        egui::Key::X => submit = true,
                        _ => {}
                    }
                }
            }
        });

        // Remap for the new dashboard paradigm:
        // A (Enter/Space) = primary action
        // B (Esc) = back / exit
        // Y (Backspace) = clear / secondary
        // X = submit/send (in new session)

        match &self.mode {
            Mode::Dashboard => {
                if up { self.dashboard.focus_up(self.rpc.has_session()); }
                if down { self.dashboard.focus_down(self.rpc.has_session()); }
                if toggle {
                    let section = self.dashboard.focused_section(self.rpc.has_session());
                    match section {
                        DashboardSection::ModelName => {
                            self.model_cursor = self.find_current_model_index();
                            self.mode = Mode::ModelSelector { selected: self.model_cursor };
                        }
                        DashboardSection::LastSession => {
                            self.session_scroll = 0;
                            self.mode = Mode::SessionView;
                        }
                        DashboardSection::NewSession => {
                            let text = self.draft.take().unwrap_or_default();
                            self.new_session_input = Some(VoiceInput::new_with_text(&text));
                            self.text_input_buffer = Some(text);
                            self.mode = Mode::NewSession;
                        }
                    }
                }
                if back {
                    // B from dashboard = exit app
                    eprintln!("[PI Link] exit from dashboard");
                    std::process::exit(0);
                }
            }
            Mode::ModelSelector { .. } => {
                let n = self.rpc.available_models().len();
                if up && n > 0 {
                    // Wrap-around: 0 → N-1
                    self.model_cursor = if self.model_cursor == 0 { n - 1 } else { self.model_cursor - 1 };
                }
                if down && n > 0 {
                    // Wrap-around: N-1 → 0
                    self.model_cursor = (self.model_cursor + 1) % n;
                }
                if toggle {
                    // A (Enter) = select the model the cursor points to
                    if let Some(m) = self.rpc.available_models().get(self.model_cursor).cloned() {
                        self.rpc.set_model(m);
                    }
                    self.mode = Mode::Dashboard;
                }
                if back {
                    // B = cancel, back without changing model
                    self.mode = Mode::Dashboard;
                }
            }
            Mode::SessionView => {
                if up {
                    // Page up in messages
                    if self.session_scroll > 0 {
                        self.session_scroll -= 1;
                    }
                }
                if down {
                    // Page down in messages
                    if let Some(session) = self.rpc.current_session() {
                        let max_page = (session.messages.len() / 4).max(0);
                        if self.session_scroll < max_page {
                            self.session_scroll += 1;
                        }
                    }
                }
                if back {
                    self.mode = Mode::Dashboard;
                }
            }
            Mode::NewSession => {
                // Compute voice usability BEFORE taking mutable borrow
                let voice_ok = self.voice_is_usable();

                // Update engine first (immutable borrows are fine)
                if let Some(ref mut vi) = self.new_session_input {
                    vi.update_engine();
                    if toggle && voice_ok { vi.toggle(); }
                }
                // Then handle actions that may replace/kill the input.
                // Clone the text up-front so we don't hold a borrow.
                let current_text = self.current_input_text();
                if submit {
                    if !current_text.is_empty() {
                        // Drop the input before starting session
                        if let Some(mut vi) = self.new_session_input.take() {
                            vi.kill_server();
                        }
                        self.text_input_buffer = None;
                        self.rpc.start_session(&current_text);
                        self.session_scroll = 0;
                        self.mode = Mode::SessionView;
                    }
                } else if back {
                    if !current_text.is_empty() {
                        self.dialog = Dialog::ExitSaveDraft;
                    } else {
                        if let Some(mut vi) = self.new_session_input.take() {
                            vi.kill_server();
                        }
                        self.text_input_buffer = None;
                        self.mode = Mode::Dashboard;
                    }
                } else if clear {
                    self.dialog = Dialog::ClearConfirm { target: ClearTarget::NewSessionInput };
                }
            }
        }
    }

    fn handle_dialog_keys(&mut self, ctx: &egui::Context) {
        if !self.is_in_dialog() { return; }

        let mut yes = false;  // A = confirm
        let mut no = false;   // B = cancel

        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                    match key {
                        egui::Key::Enter | egui::Key::Space => yes = true,
                        egui::Key::Escape => no = true,
                        _ => {}
                    }
                }
            }
        });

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
            Dialog::ExitSaveDraft => {
                if yes {
                    // Save draft and exit
                    let text = self.current_input_text();
                    self.draft = Some(text);
                    if let Some(mut vi) = self.new_session_input.take() {
                        vi.kill_server();
                    }
                    self.text_input_buffer = None;
                    self.mode = Mode::Dashboard;
                }
                if no {
                    // Discard and exit
                    if let Some(mut vi) = self.new_session_input.take() {
                        vi.kill_server();
                    }
                    self.text_input_buffer = None;
                    self.mode = Mode::Dashboard;
                }
            }
            Dialog::None => {}
        }
    }

    fn find_current_model_index(&self) -> usize {
        let current = self.rpc.current_model();
        match current {
            Some(cm) => self.rpc.available_models()
                .iter()
                .position(|m| m == cm)
                .unwrap_or(0),
            None => 0,
        }
    }

    /// Returns true if STT is ready/usable. False if Loading too long or Failed.
    fn voice_is_usable(&self) -> bool {
        if let Some(ref vi) = self.new_session_input {
            let elapsed = vi.born.elapsed().as_secs();
            match vi.phase() {
                SttPhase::Failed(_) => false,
                SttPhase::Loading if elapsed as u64 >= STT_LOADING_TIMEOUT_SECS => false,
                _ => true,
            }
        } else {
            true // no VoiceInput created yet, assume ok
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

    // ── rendering ───────────────────────────────────────────────────────

    fn draw_dialog(&mut self, ctx: &egui::Context) {
        match &self.dialog {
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
                                    .size(FONT_BODY)
                                    .strong(),
                            );
                            ui.add_space(DIALOG_TITLE_HINT_GAP);
                            ui.label(
                                egui::RichText::new("A: Да  B: Нет")
                                    .color(MUTED)
                                    .size(FONT_SMALL),
                            );
                        });
                    });
            }
            Dialog::ExitSaveDraft => {
                egui::Window::new("save_draft")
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
                        ui.set_width(DIALOG_WIDTH_DRAFT);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Сохранить в черновик?")
                                    .color(WHITE)
                                    .size(FONT_BODY)
                                    .strong(),
                            );
                            ui.add_space(DIALOG_TITLE_HINT_GAP);
                            ui.label(
                                egui::RichText::new("A: Да (сохранить)  B: Нет (отменить)")
                                    .color(MUTED)
                                    .size(FONT_SMALL),
                            );
                        });
                    });
            }
        }
    }

    fn draw_model_selector(&mut self, ctx: &egui::Context) {
        let models = self.rpc.available_models().to_vec();
        let cursor = self.model_cursor;
        let current_model = self.rpc.current_model().cloned();
        let n = models.len();

        // Selected index: which model is currently active (shown in focus)
        let selected_idx = match &current_model {
            Some(cm) => models.iter().position(|m| m == cm),
            None => None,
        };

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
                ui.label(
                    egui::RichText::new("Select Model")
                        .color(WHITE)
                        .size(FONT_TITLE)
                        .strong(),
                );
                ui.add_space(SECTION_SPACING_Y);

                // Reserve space for the bottom hint bar
                let content_h = ui.available_height() - HINT_BAR_RESERVED;

                ui.allocate_ui(
                    egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                    |ui| {
                        if n == 0 {
                            ui.label(
                                egui::RichText::new("(no models available)")
                                    .color(MUTED)
                                    .size(FONT_BODY),
                            );
                            return;
                        }

                        // Compute scroll offset to keep cursor in center (pin to edges)
                        let visible_rows = (ui.available_height() / MODEL_SELECTOR_ROW_H).floor().max(1.0) as usize;
                        let half = visible_rows / 2;

                        let scroll_offset = if n <= visible_rows {
                            0.0
                        } else if cursor < half {
                            0.0 // pin to top
                        } else if cursor > n - (visible_rows - half) {
                            (n - visible_rows) as f32 * MODEL_SELECTOR_ROW_H // pin to bottom
                        } else {
                            (cursor as f32 - half as f32) * MODEL_SELECTOR_ROW_H // cursor in center
                        };

                        let sa = egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .scroll_offset(egui::vec2(0.0, scroll_offset));

                        sa.show(ui, |ui| {
                            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                ui.spacing_mut().item_spacing.y = MODEL_SELECTOR_ROW_GAP;
                                for (i, model) in models.iter().enumerate() {
                                    let is_selected = selected_idx == Some(i);
                                    let is_cursor = i == cursor;

                                    // Display:
                                    // - selected + cursor: "▶ " (yellow, primary focus)
                                    // - selected only:    "★ " (yellow, current active model)
                                    // - cursor only:      "→ " (white, navigating)
                                    // - normal:           "  "
                                    let prefix = if is_selected && is_cursor {
                                        "\u{25B6} "
                                    } else if is_selected {
                                        "\u{2605} "
                                    } else if is_cursor {
                                        "\u{2192} "
                                    } else {
                                        "  "
                                    };

                                    let text = format!(
                                        "{}{}/{}",
                                        prefix, model.provider, model.model
                                    );

                                    // Colors:
                                    // - selected (current model): always YELLOW — always in "focus"
                                    // - cursor (not selected): highlighted with bold white + accent bg
                                    // - normal: white
                                    let (col, bg) = if is_selected && is_cursor {
                                        (ACCENT_YELLOW, None) // yellow = primary focus
                                    } else if is_selected {
                                        (ACCENT_YELLOW, None)  // yellow = current active
                                    } else if is_cursor {
                                        (WHITE, Some(SECTION_FOCUS_BG)) // cursor target
                                    } else {
                                        (WHITE, None)
                                    };

                                    let row_frame = match bg {
                                        Some(c) => Some(
                                            egui::Frame::default()
                                                .fill(c)
                                                .rounding(egui::Rounding::same(MODEL_SELECTOR_HIGHLIGHT_ROUNDING))
                                                .inner_margin(egui::Margin {
                                                    left: MODEL_SELECTOR_HIGHLIGHT_PADDING_H,
                                                    right: MODEL_SELECTOR_HIGHLIGHT_PADDING_H,
                                                    top: MODEL_SELECTOR_HIGHLIGHT_PADDING_V,
                                                    bottom: MODEL_SELECTOR_HIGHLIGHT_PADDING_V,
                                                })
                                        ),
                                        None => None,
                                    };

                                    if let Some(frame) = row_frame {
                                        frame.show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(&text)
                                                    .color(col)
                                                    .size(FONT_BODY)
                                                    .strong(),
                                            );
                                        });
                                    } else {
                                        ui.label(
                                            egui::RichText::new(&text)
                                                .color(col)
                                                .size(FONT_BODY)
                                                .strong(),
                                        );
                                    }
                                }
                            });
                        });
                    },
                );

                // ── Bottom hint bar ─────────────────────────────────────
                HintBar::show_from_slice(ui, &HINT_SELECT_BACK);
            });
    }

    fn draw_session_view(&mut self, ctx: &egui::Context) {
        let session = match self.rpc.current_session() {
            Some(s) => s.clone(),
            None => {
                self.mode = Mode::Dashboard;
                return;
            }
        };

        let page_size = SESSION_PAGE_SIZE;
        let start = self.session_scroll * page_size;
        let end = (start + page_size).min(session.messages.len());
        let visible = &session.messages[start..end];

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
                // Reserve space for the bottom hint bar
                let content_h = ui.available_height() - HINT_BAR_RESERVED;

                ui.allocate_ui(
                    egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                    |ui| {
                        // Header: session title + status
                        ui.horizontal(|ui| {
                            let (status_text, status_col) = match session.status {
                                crate::session::SessionStatus::Working =>
                                    ("● Working", STATUS_WORKING),
                                crate::session::SessionStatus::WaitingUserInput =>
                                    ("● Waiting Input", STATUS_WAITING),
                                crate::session::SessionStatus::Done =>
                                    ("✓ Done", STATUS_DONE),
                            };
                            ui.label(
                                egui::RichText::new(&session.title)
                                    .color(WHITE)
                                    .size(FONT_BODY)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(status_text)
                                        .color(status_col)
                                        .size(FONT_SMALL),
                                );
                            });
                        });

                        ui.add_space(SECTION_SPACING_Y);

                        // Messages area with frame
                        let avail_h = ui.available_height();
                        frame_fullscreen().show(ui, |ui| {
                            ui.set_height(avail_h);
                            ui.set_max_height(avail_h);
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                        ui.spacing_mut().item_spacing.y = MESSAGE_SPACING_Y;
                                        for msg in visible {
                                            let (col, prefix) = match msg.role {
                                                crate::session::MessageRole::System =>
                                                    (MUTED, "[system]"),
                                                crate::session::MessageRole::User =>
                                                    (ACCENT, "> "),
                                                crate::session::MessageRole::Assistant =>
                                                    (WHITE, ""),
                                            };
                                            ui.label(
                                                egui::RichText::new(format!("{}{}", prefix, msg.content))
                                                    .color(col)
                                                    .size(FONT_BODY),
                                            );
                                        }
                                    });
                                });
                        });
                    },
                );

                // ── Bottom hint bar ─────────────────────────────────────
                HintBar::show_from_slice(ui, &hint_scroll_back(start + 1, session.messages.len()));
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll RPC
        self.rpc.poll();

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
            Mode::ModelSelector { .. } => {
                self.draw_model_selector(ctx);
            }
            Mode::SessionView => {
                self.draw_session_view(ctx);
            }
            Mode::NewSession => {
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
                        // Determine if VoiceInput is usable (STT loaded)
                        // or if we need to fall back to text input.
                        let use_voice = self.voice_is_usable();

                        // Reserve space for hint bar at bottom
                        let content_h = ui.available_height() - HINT_BAR_RESERVED;

                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                            |ui| {
                                if use_voice {
                                    let avail = ui.available_size();
                                    if let Some(ref mut vi) = self.new_session_input {
                                        vi.update_engine();
                                        vi.draw(ui, avail);
                                    }
                                } else {
                                    // ── Text input fallback (Mac, or STT failed) ──
                                    ui.label(
                                        egui::RichText::new("✎ Text Input")
                                            .color(WHITE)
                                            .size(FONT_BODY)
                                            .strong(),
                                    );
                                    ui.add_space(VOICE_TEXT_PADDING);
                                    let text_h = (ui.available_height() - VOICE_METRICS_H).max(VOICE_TEXT_MIN_H);

                                    frame_panel().show(ui, |ui| {
                                        ui.set_height(text_h);
                                        ui.set_max_height(text_h);
                                        if let Some(ref mut text) = self.text_input_buffer {
                                            egui::TextEdit::multiline(text)
                                                .hint_text("Type your prompt here…")
                                                .desired_width(f32::INFINITY)
                                                .desired_rows(TEXT_EDIT_DESIRED_ROWS)
                                                .show(ui);
                                        }
                                    });
                                }
                            },
                        );

                        // ── Bottom hint bar ─────────────────────────────
                        let buttons: &[HintButton] = if use_voice {
                            &HINT_VOICE
                        } else {
                            &HINT_TEXT
                        };
                        HintBar::show_from_slice(ui, buttons);
                    });
            }
        }

        // Draw dialog overlay last
        if showing_dialog {
            self.draw_dialog(ctx);
        }
    }
}
