// PI Link — Dashboard mode.
//
// Full-screen layout with visual sections.  Sections can be informational
// (tokens display) or interactive (model name, last session, new session).
// Interactive sections respond to focus (d-pad / joystick navigation).
//
// Focus navigation: d-pad Up/Down or analog stick moves between sections.
// A = activate focused section → open its fullscreen mode.
// B = exit app (from dashboard).

use eframe::egui;
use crate::session::{PiRpcClient, RpcState};
use crate::theme::*;

// ── Height reserved for the bottom hint bar ─────────────────────────────
const HINT_BAR_H: f32 = 44.0;
const HINT_MARGIN: f32 = 8.0;

// ── Focusable section indices ───────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashboardSection {
    ModelName,
    LastSession,
    NewSession,
}

impl DashboardSection {
    /// All sections in vertical navigation order.
    fn all() -> &'static [DashboardSection] {
        &[
            DashboardSection::ModelName,
            DashboardSection::LastSession,
            DashboardSection::NewSession,
        ]
    }

    fn index(&self, has_session: bool) -> usize {
        match self {
            DashboardSection::ModelName => 0,
            DashboardSection::LastSession => 1, // skipped if no session
            DashboardSection::NewSession => if has_session { 2 } else { 1 },
        }
    }
}

// ── Dashboard state ─────────────────────────────────────────────────────

pub struct Dashboard {
    focused: usize, // index into visible sections list
}

impl Dashboard {
    pub fn new() -> Self {
        Self { focused: 0 }
    }

    pub fn focused_section(&self, has_session: bool) -> DashboardSection {
        let sections = visible_sections(has_session);
        sections[self.focused.min(sections.len().saturating_sub(1))]
    }

    /// Move focus up (decrement index). Returns true if focus changed.
    pub fn focus_up(&mut self, _has_session: bool) -> bool {
        if self.focused > 0 {
            self.focused -= 1;
            true
        } else {
            false
        }
    }

    /// Move focus down (increment index). Returns true if focus changed.
    pub fn focus_down(&mut self, has_session: bool) -> bool {
        let max = visible_sections(has_session).len();
        if self.focused + 1 < max {
            self.focused += 1;
            true
        } else {
            false
        }
    }

    // ── rendering ───────────────────────────────────────────────────────

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) -> Option<DashboardSection> {
        let has_session = rpc.has_session();
        let focused = self.focused_section(has_session);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(BG)
                    .inner_margin(egui::Margin { left: 12.0, right: 12.0, top: 10.0, bottom: 4.0 }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);

                // Reserve space for the bottom hint bar (always present).
                let content_h = ui.available_height() - HINT_BAR_H - HINT_MARGIN;

                // ── Main content inside a fixed-height box ──────────────
                ui.allocate_ui(
                    egui::vec2(ui.available_width().max(0.0), content_h.max(0.0)),
                    |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);

                        // ── Header: connection dot | model name | tokens ──
                        self.draw_header(ui, rpc, focused);

                        ui.add_space(8.0);

                        // ── Last session card (full width) ──────────────
                        if has_session {
                            self.draw_last_session_card(ui, rpc, ctx, focused);
                            ui.add_space(6.0);
                        }

                        // ── New session button (small square, left-aligned) ──
                        self.draw_new_session_button(ui, focused);
                    },
                );

                // ── Bottom hint bar ─────────────────────────────────────
                ui.add_space(HINT_MARGIN);
                self.draw_hint_bar(ui);
            });

        None
    }

    // ── Header ──────────────────────────────────────────────────────────

    fn draw_header(
        &self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        focused: DashboardSection,
    ) {
        let model_text = rpc.current_model().display_name();
        let tokens_text = rpc.token_usage().display_short();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            // Connection status dot
            let (conn_col, conn_label) = match rpc.state() {
                RpcState::Connected => (STATUS_DONE, "●"),
                RpcState::Connecting => (ACCENT_YELLOW, "◌"),
                RpcState::Error(_) => (egui::Color32::from_rgb(220, 50, 50), "✗"),
                RpcState::Disconnected => (MUTED, "○"),
            };
            ui.label(
                egui::RichText::new(conn_label)
                    .color(conn_col)
                    .size(FONT_SMALL),
            );

            // Model name (section 1: focused = yellow)
            let model_focused = focused == DashboardSection::ModelName;
            let model_col = if model_focused { ACCENT_YELLOW } else { WHITE };
            ui.label(
                egui::RichText::new(&model_text)
                    .color(model_col)
                    .size(FONT_TITLE)
                    .strong(),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(&tokens_text)
                        .color(WHITE)
                        .size(FONT_TITLE)
                        .strong(),
                );
            });
        });
    }

    // ── Last Session card (full width) ──────────────────────────────────

    fn draw_last_session_card(
        &self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        ctx: &egui::Context,
        focused: DashboardSection,
    ) {
        if let Some(session) = rpc.current_session() {
            let session_focused = focused == DashboardSection::LastSession;
            let (status_col, status_bg) = match session.status {
                crate::session::SessionStatus::Working =>
                    (STATUS_WORKING, STATUS_WORKING.linear_multiply(0.15)),
                crate::session::SessionStatus::WaitingUserInput =>
                    (STATUS_WAITING, STATUS_WAITING.linear_multiply(0.15)),
                crate::session::SessionStatus::Done =>
                    (STATUS_DONE, STATUS_DONE.linear_multiply(0.15)),
            };

            let section_frame = egui::Frame::default()
                .fill(status_bg)
                .stroke(egui::Stroke::new(
                    if session_focused { 2.0 } else { 1.0 },
                    if session_focused { ACCENT_YELLOW } else { status_col },
                ))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(egui::Margin::same(10.0));

            section_frame.show(ui, |ui| {
                // Always stretch to full available width
                ui.set_min_width(ui.available_width().max(0.0));

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width().max(0.0));
                        let title = truncate_two_lines(&session.title, 40);
                        ui.label(
                            egui::RichText::new(&title)
                                .color(WHITE)
                                .size(FONT_BODY)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            // Status dot + label
                            let dot_size = 6.0;
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(dot_size, dot_size),
                                egui::Sense::hover(),
                            );
                            ui.painter().circle_filled(rect.center(), 3.0, status_col);
                            if session.status != crate::session::SessionStatus::Done {
                                let t = ctx.input(|i| i.time);
                                let pulse = ((t * 3.0).sin() * 0.5 + 0.5) as f32;
                                let pulse_col = egui::Color32::from_rgba_unmultiplied(
                                    status_col.r(), status_col.g(), status_col.b(),
                                    (pulse * 200.0) as u8,
                                );
                                let (rect2, _) = ui.allocate_exact_size(
                                    egui::vec2(dot_size, dot_size),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(rect2.center(), 2.5, pulse_col);
                            }
                            ui.label(
                                egui::RichText::new(session.status.label())
                                    .color(status_col)
                                    .size(FONT_SMALL),
                            );
                        });
                    });
                });
            });
        }
    }

    // ── New Session button (small square, left-aligned) ─────────────────

    fn draw_new_session_button(&self, ui: &mut egui::Ui, focused: DashboardSection) {
        let new_session_focused = focused == DashboardSection::NewSession;
        let btn_size = 72.0;

        // Left-align the small button
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            let ns_frame = egui::Frame::default()
                .fill(if new_session_focused {
                    STATUS_WORKING.linear_multiply(0.5)
                } else {
                    STATUS_WORKING.linear_multiply(0.25)
                })
                .stroke(egui::Stroke::new(
                    if new_session_focused { 2.0 } else { 1.5 },
                    if new_session_focused { ACCENT_YELLOW } else { STATUS_WORKING },
                ))
                .rounding(egui::Rounding::same(10.0))
                .inner_margin(egui::Margin::same(6.0));

            ns_frame.show(ui, |ui| {
                ui.set_width(btn_size);
                ui.set_height(btn_size);
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.add_space((btn_size - 48.0) / 2.0);
                    ui.label(
                        egui::RichText::new("+")
                            .color(WHITE)
                            .size(FONT_HUGE)
                            .strong(),
                    );
                });
            });
        });
    }

    // ── Bottom hint bar ─────────────────────────────────────────────────

    fn draw_hint_bar(&self, ui: &mut egui::Ui) {
        // Reserve remaining width
        let w = ui.available_width().max(0.0);

        egui::Frame::default()
            .fill(egui::Color32::from_rgb(40, 44, 60))
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin { left: 16.0, right: 12.0, top: 8.0, bottom: 6.0 })
            .show(ui, |ui| {
                ui.set_width(w);
                ui.set_height(HINT_BAR_H - 14.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("⇅: Navigate   A: Select   B: Exit")
                            .color(WHITE)
                            .size(FONT_HINT)
                            .strong(),
                    );
                });
            });
    }
}

fn visible_sections(has_session: bool) -> Vec<DashboardSection> {
    let mut sections = vec![DashboardSection::ModelName];
    if has_session {
        sections.push(DashboardSection::LastSession);
    }
    sections.push(DashboardSection::NewSession);
    sections
}

fn truncate_two_lines(text: &str, max_chars_per_line: usize) -> String {
    if text.len() <= max_chars_per_line {
        return text.to_string();
    }
    let line1 = if text.len() > max_chars_per_line {
        format!("{}…", &text[..max_chars_per_line.saturating_sub(1)])
    } else {
        text.to_string()
    };
    format!("{}\n", line1)
}
