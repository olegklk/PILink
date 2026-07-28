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
    hint_select_back, hint_voice, hint_text, hint_scroll_back};
use crate::model_selector::ModelSelector;
use crate::screen_header::ScreenHeader;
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
    ModelSelector,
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
    /// Model selector component.
    model_selector: ModelSelector,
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
            model_selector: ModelSelector::new(),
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
        let mut page_up = false;
        let mut page_down = false;

        // PageUp / PageDown are the canonical page-navigation keys; on
        // Mac we also accept Q / Z as aliases (Q=pageUp, Z=pageDown) so the
        // on-screen hint bar's `[Q]`/`[Z]` labels match real behaviour.
        // On Anbernic the device's gptokeyb maps the L1/R1 gamepad buttons
        // to PageUp/PageDown key codes (see anbernic_setup.md §9.4).
        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                    match key {
                        egui::Key::Enter | egui::Key::Space => toggle = true,
                        egui::Key::Escape => back = true,
                        egui::Key::ArrowUp => up = true,
                        egui::Key::ArrowDown => down = true,
                        egui::Key::Backspace | egui::Key::Y => clear = true,
                        egui::Key::X => submit = true,
                        egui::Key::PageUp | egui::Key::Q => page_up = true,
                        egui::Key::PageDown | egui::Key::Z => page_down = true,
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
                // PageUp/PageDown move between sections too (only 3 sections,
                // so a page step == a single step).
                if page_up { self.dashboard.focus_up(self.rpc.has_session()); }
                if page_down { self.dashboard.focus_down(self.rpc.has_session()); }
                if toggle {
                    let section = self.dashboard.focused_section(self.rpc.has_session());
                    match section {
                        DashboardSection::ModelName => {
                            self.model_selector.sync_with_current(
                                self.rpc.available_models(),
                                self.rpc.current_model(),
                            );
                            self.mode = Mode::ModelSelector;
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
            Mode::ModelSelector => {
                let n = self.rpc.available_models().len();
                if up { self.model_selector.focus_up(n); }
                if down { self.model_selector.focus_down(n); }
                if page_up { self.model_selector.page_up(n); }
                if page_down { self.model_selector.page_down(n); }
                if toggle {
                    if let Some(m) = self.model_selector.cursor_model(self.rpc.available_models()).cloned() {
                        self.rpc.set_model(m);
                    }
                    self.mode = Mode::Dashboard;
                }
                if back {
                    self.mode = Mode::Dashboard;
                }
            }
            Mode::SessionView => {
                if up {
                    // Page up in messages (single page step)
                    if self.session_scroll > 0 {
                        self.session_scroll -= 1;
                    }
                }
                if down {
                    // Page down in messages (single page step)
                    if let Some(session) = self.rpc.current_session() {
                        let max_page = (session.messages.len() / 4).max(0);
                        if self.session_scroll < max_page {
                            self.session_scroll += 1;
                        }
                    }
                }
                // PageUp/PageDown: larger jump (5 pages) for faster scrolling.
                if page_up {
                    self.session_scroll = self.session_scroll.saturating_sub(5);
                }
                if page_down {
                    if let Some(session) = self.rpc.current_session() {
                        let max_page = (session.messages.len() / 4).max(0);
                        self.session_scroll = (self.session_scroll + 5).min(max_page);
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
                let av = self.rpc.model_availability();
                ScreenHeader::new("Select Model")
                    .draw_with_availability(ui, &av);
                ui.add_space(SECTION_SPACING_Y);

                let avail_after_header = ui.available_height();
                let content_h = avail_after_header - HINT_BAR_RESERVED;

                let models = self.rpc.available_models();
                match av {
                    crate::session::ModelAvailability::ConnectingRelay { .. } => {
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        draw_loading_area(ui, content_h, "Connecting to PI relay", spinner);
                    }
                    crate::session::ModelAvailability::StartingPi { elapsed_secs } => {
                        eprintln!("[ui-model-sel] BRANCH: StartingPi ({elapsed_secs:.1}s)");
                        let spinner = animate_spinner(ctx, &SPINNER_GLYPHS, SPINNER_FPS);
                        let title = format!("Starting PI daemon  [{elapsed_secs:.0}s]");
                        draw_loading_area(ui, content_h, &title, spinner);
                    }
                    crate::session::ModelAvailability::RelayUnavailable { .. } => {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                            |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(content_h / 4.0);
                                    ui.label(
                                        egui::RichText::new("PI relay unreachable")
                                            .color(egui::Color32::from_rgb(220, 50, 50))
                                            .size(FONT_BODY)
                                            .strong(),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new("Make sure the relay is running")
                                            .color(MUTED)
                                            .size(FONT_SMALL),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(format!("  PI_RPC_HOST={}", std::env::var("PI_RPC_HOST").unwrap_or_else(|_| crate::platform::current().default_rpc_host().into())))
                                            .color(MUTED)
                                            .size(FONT_SMALL),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("  PI_RPC_PORT={}", std::env::var("PI_RPC_PORT").unwrap_or_else(|_| crate::platform::current().default_rpc_port().to_string())))
                                            .color(MUTED)
                                            .size(FONT_SMALL),
                                    );
                                });
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(models) if models.is_empty() => {
                        ui.allocate_ui(
                            egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("(no models available)")
                                        .color(MUTED)
                                        .size(FONT_BODY),
                                );
                            },
                        );
                    }
                    crate::session::ModelAvailability::Available(_) => {
                        self.model_selector.draw(ui, models, content_h);
                    }
                }

                // ── Bottom hint bar ─────────────────────────────────────────
                HintBar::show_from_slice(ui, &hint_select_back());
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
                        // Header: session title (left) + live status (right, next to connection dot)
                        let (status_text, status_col) = match session.status {
                            crate::session::SessionStatus::Working =>
                                ("Working", STATUS_WORKING),
                            crate::session::SessionStatus::WaitingUserInput =>
                                ("Waiting Input", STATUS_WAITING),
                            crate::session::SessionStatus::Done =>
                                ("Done", STATUS_DONE),
                        };
                        ScreenHeader::new(&session.title)
                            .title_color(WHITE)
                            .trailing_text(status_text, status_col)
                            .draw(ui, &self.rpc);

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
                HintBar::show_from_slice(ui, &hint_scroll_back());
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
            Mode::ModelSelector => {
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
                                    ScreenHeader::new("✎ Text Input").draw(ui, &self.rpc);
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
                        let buttons: Vec<HintButton> = if use_voice {
                            hint_voice()
                        } else {
                            hint_text()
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
                        .size(FONT_BODY)
                        .strong(),
                );

                ui.add_space(12.0);

                // Animated spinner character
                ui.label(
                    egui::RichText::new(spinner)
                        .color(WHITE)
                        .size(FONT_HUGE)
                        .strong(),
                );
            });
        },
    );
}
