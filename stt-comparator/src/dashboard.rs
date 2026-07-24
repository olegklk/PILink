// PI Link — Dashboard mode.
//
// Full-screen layout with focusable sections:
//   - Model name       (A → ModelSelector)
//   - Last session     (A → SessionView)
//   - New session [+]  (A → NewSession)
//
// B = exit app.
// D-pad Up/Down moves focus between sections.

use eframe::egui;

use crate::hint_bar::{HintBar, HintButton};
use crate::session::{PiRpcClient, RpcState};
use crate::theme::*;

// ── Focusable section indices ───────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashboardSection {
    ModelName,
    LastSession,
    NewSession,
}

// ── Dashboard state ─────────────────────────────────────────────────────

pub struct Dashboard {
    focused: usize,
}

impl Dashboard {
    pub fn new() -> Self {
        Self { focused: 0 }
    }

    pub fn focused_section(&self, has_session: bool) -> DashboardSection {
        let sections = visible_sections(has_session);
        sections[self.focused.min(sections.len().saturating_sub(1))]
    }

    pub fn focus_up(&mut self, _has_session: bool) -> bool {
        if self.focused > 0 { self.focused -= 1; true } else { false }
    }

    pub fn focus_down(&mut self, has_session: bool) -> bool {
        let max = visible_sections(has_session).len();
        if self.focused + 1 < max { self.focused += 1; true } else { false }
    }

    // ─ rendering ───────────────────────────────────────────────────────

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
                    .inner_margin(egui::Margin {
                        left: PANEL_MARGIN_H,
                        right: PANEL_MARGIN_H,
                        top: PANEL_MARGIN_TOP,
                        bottom: PANEL_MARGIN_BOTTOM,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SECTION_SPACING_X, SECTION_SPACING_Y);

                // 1. Content — header + cards + new-session button
                self.draw_header(ui, rpc, focused);
                ui.add_space(SECTION_SPACING_Y);
                if has_session {
                    self.draw_last_session_card(ui, rpc, ctx, focused);
                    ui.add_space(SECTION_SPACING_Y);
                }
                self.draw_new_session_button(ui, focused);

                // 2. Push cursor to the bottom, then render HintBar
                let remaining = ui.available_height() - HINT_BAR_RESERVED;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }
                HintBar::show_from_slice(ui, &HINT_NAVIGATE_DASHBOARD);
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
        let model_text = rpc.current_model()
            .map(|m| m.display_name())
            .unwrap_or_else(|| "…".to_string());
        let tokens_text = rpc.token_usage().display_short();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = HEADER_DOT_MODEL_GAP;

            let (conn_col, conn_label) = match rpc.state() {
                RpcState::Connected => (STATUS_DONE, "●"),
                RpcState::Connecting => (ACCENT_YELLOW, "◌"),
                RpcState::Error(_) => (egui::Color32::from_rgb(220, 50, 50), ""),
                RpcState::Disconnected => (MUTED, "○"),
            };
            ui.label(
                egui::RichText::new(conn_label)
                    .color(conn_col)
                    .size(FONT_SMALL),
            );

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
                    (STATUS_WORKING, STATUS_WORKING.linear_multiply(SESSION_CARD_BG_ALPHA)),
                crate::session::SessionStatus::WaitingUserInput =>
                    (STATUS_WAITING, STATUS_WAITING.linear_multiply(SESSION_CARD_BG_ALPHA)),
                crate::session::SessionStatus::Done =>
                    (STATUS_DONE, STATUS_DONE.linear_multiply(SESSION_CARD_BG_ALPHA)),
            };

            let section_frame = egui::Frame::default()
                .fill(status_bg)
                .stroke(egui::Stroke::new(
                    if session_focused { SESSION_CARD_BORDER_W_FOCUS } else { SESSION_CARD_BORDER_W_NORMAL },
                    if session_focused { ACCENT_YELLOW } else { status_col },
                ))
                .rounding(egui::Rounding::same(SESSION_CARD_ROUNDING))
                .inner_margin(egui::Margin::same(SESSION_CARD_PADDING));

            section_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width().max(0.0));

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width().max(0.0));
                        let title = truncate_two_lines(&session.title, SESSION_TITLE_MAX_CHARS);
                        ui.label(
                            egui::RichText::new(&title)
                                .color(WHITE)
                                .size(FONT_BODY)
                                .strong(),
                        );
                        ui.add_space(STATUS_DOT_LABEL_GAP);
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(STATUS_DOT_DIAMETER, STATUS_DOT_DIAMETER),
                                egui::Sense::hover(),
                            );
                            ui.painter().circle_filled(rect.center(), STATUS_DOT_RADIUS, status_col);
                            if session.status != crate::session::SessionStatus::Done {
                                let t = ctx.input(|i| i.time);
                                let pulse = ((t * STATUS_PULSE_FREQ).sin() * 0.5 + 0.5) as f32;
                                let pulse_col = egui::Color32::from_rgba_unmultiplied(
                                    status_col.r(), status_col.g(), status_col.b(),
                                    (pulse * STATUS_PULSE_ALPHA_MAX) as u8,
                                );
                                let (rect2, _) = ui.allocate_exact_size(
                                    egui::vec2(STATUS_DOT_DIAMETER, STATUS_DOT_DIAMETER),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(rect2.center(), STATUS_PULSE_RADIUS, pulse_col);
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

    // ─ New Session button (small square, left-aligned) ─────────────────

    fn draw_new_session_button(&self, ui: &mut egui::Ui, focused: DashboardSection) {
        let new_session_focused = focused == DashboardSection::NewSession;

        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            let ns_frame = egui::Frame::default()
                .fill(if new_session_focused {
                    STATUS_WORKING.linear_multiply(0.5)
                } else {
                    STATUS_WORKING.linear_multiply(0.25)
                })
                .stroke(egui::Stroke::new(
                    if new_session_focused { SESSION_CARD_BORDER_W_FOCUS } else { 1.5 },
                    if new_session_focused { ACCENT_YELLOW } else { STATUS_WORKING },
                ))
                .rounding(egui::Rounding::same(NEW_SESSION_BTN_ROUNDING))
                .inner_margin(egui::Margin::same(0.0));

            ns_frame.show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(NEW_SESSION_BTN_SIZE, NEW_SESSION_BTN_SIZE),
                    egui::Sense::hover(),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(FONT_HUGE),
                    WHITE,
                );
            });
        });
    }
}

// ── module-private button sets ──────────────────────────────────────────

static HINT_NAVIGATE_DASHBOARD: [HintButton; 3] = [
    HintButton::new("↑↓", "Navigate"),
    HintButton::new("A", "Select"),
    HintButton::new("B", "Exit"),
];

// ─ helpers ─────────────────────────────────────────────────────────────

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
