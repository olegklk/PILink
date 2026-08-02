// PI Link — Dashboard mode.
//
// Full-screen layout with focusable sections:
//   1. Model name       (A → ModelSelector)
//   2. Sessions section ([All sessions] / [Last session])
//   3. New session [+]  (A → NewSession)
//
// Tab cycles focus through sections (Model → Session → NewSession → Model).
// Up/Down navigate within active section or cross boundaries:
//   - Up at top of Session → switch to ModelName
//   - Down at bottom of Session → switch to NewSession
//
// All session items and [+] use [ ] brackets styling:
//   - Not focused: dim brackets, white font
//   - Focused: yellow brackets, cyan font

use eframe::egui;

use crate::hint_bar::{self, HintBar};
use crate::screen_header::ScreenHeader;
use crate::session::PiRpcClient;
use crate::theme::*;

// ── Focusable section indices ───────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardSection {
    ModelName,
    Sessions,      // sub-cursor: 0 = All Sessions, 1 = Last Session
    NewSession,
}

// ── Dashboard state ─────────────────────────────────────────────────────

pub struct Dashboard {
    focused: usize,
    /// 0 = All Sessions, 1 = Last Session (when Sessions section is focused)
    session_sub_cursor: usize,
}

const SESSIONS_SUB_COUNT: usize = 2;

impl Dashboard {
    pub fn new() -> Self {
        Self {
            focused: 1, // Start on sessions section
            session_sub_cursor: 0,
        }
    }

    pub fn focused_section(&self) -> DashboardSection {
        let sections = [
            DashboardSection::ModelName,
            DashboardSection::Sessions,
            DashboardSection::NewSession,
        ];
        sections[self.focused % sections.len()]
    }

    /// Cycle focus forward: Model → Sessions → NewSession → Model (Tab key).
    pub fn cycle_focus(&mut self) {
        self.focused = (self.focused + 1) % 3;
        if self.focused_section() == DashboardSection::Sessions {
            self.session_sub_cursor = 0;
        }
    }

    /// Move focus up — handles boundary crossing.
    /// If at Session and cursor==0, move to ModelName.
    pub fn focus_up(&mut self) {
        match self.focused_section() {
            DashboardSection::Sessions => {
                if self.session_sub_cursor > 0 {
                    self.session_sub_cursor -= 1;
                } else {
                    // At top of sessions → go to ModelName
                    self.focused = 0;
                }
            }
            DashboardSection::NewSession => {
                self.focused = 1; // go to Sessions (cursor = 1 by default)
                self.session_sub_cursor = 1;
            }
            DashboardSection::ModelName => {
                // Already at top, do nothing
            }
        }
    }

    /// Move focus down — handles boundary crossing.
    /// If at Session and cursor==1, move to NewSession.
    pub fn focus_down(&mut self) {
        match self.focused_section() {
            DashboardSection::ModelName => {
                self.focused = 1; // go to Sessions
                self.session_sub_cursor = 0;
            }
            DashboardSection::Sessions => {
                if self.session_sub_cursor + 1 < SESSIONS_SUB_COUNT {
                    self.session_sub_cursor += 1;
                } else {
                    // At bottom of sessions → go to NewSession
                    self.focused = 2;
                }
            }
            DashboardSection::NewSession => {
                // Already at bottom, do nothing
            }
        }
    }

    pub fn session_sub_cursor(&self) -> usize {
        self.session_sub_cursor
    }

    // ── rendering ───────────────────────────────────────────────────────

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) {
        let focused = self.focused_section();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::BLACK)
                    .inner_margin(egui::Margin {
                        left: PANEL_MARGIN_H,
                        right: PANEL_MARGIN_H,
                        top: PANEL_MARGIN_TOP,
                        bottom: PANEL_MARGIN_BOTTOM,
                    }),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(SECTION_SPACING_X, SECTION_SPACING_Y);

                // 1. Header
                self.draw_header(ui, rpc, focused);
                ui.add_space(SECTION_SPACING_Y * 2.0);

                // 2. Sessions section (fixed height)
                self.draw_sessions_section(ui, rpc, focused);

                // 3. New session button [+]
                self.draw_new_session_button(ui, focused);
            });

        // 4. Hint bar at bottom of screen
        egui::TopBottomPanel::bottom("dashboard_hintbar")
            .frame(
                egui::Frame::default()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(4.0)),
            )
            .show(ctx, |ui| {
                HintBar::show_from_slice(ui, &hint_bar::hint_navigate());
            });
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

        let title_col = if focused == DashboardSection::ModelName { ACCENT_YELLOW } else { WHITE };
        ScreenHeader::new(&model_text)
            .title_color(title_col)
            .trailing_text(&tokens_text, WHITE)
            .draw(ui, rpc);
    }

    // ── Sessions section ────────────────────────────────────────────────
    //
    // A bordered section with two rows:
    //   [ All sessions...      ← cursor 0
    //     Last session         ← cursor 1
    //   ]
    // Uses [ ] bracket styling for each row (no full frame border).

    fn draw_sessions_section(
        &mut self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        focused: DashboardSection,
    ) {
        let section_focused = focused == DashboardSection::Sessions;
        let sub_cursor = self.session_sub_cursor;
        let has_history = rpc.has_history();
        let history_count = rpc.session_history().len();

        // Calculate section height based on content
        let row_h = 44.0;
        let row_spacing = 6.0;
        let frame_padding = 8.0 * 2.0; // top + bottom
        let section_height = if !has_history || history_count == 0 {
            // Single row
            row_h + frame_padding
        } else {
            // Two rows with spacing
            row_h * 2.0 + row_spacing + frame_padding
        };

        // Reserve fixed height for the section (don't stretch)
        ui.allocate_ui(egui::vec2(ui.available_width(), section_height), |ui| {
            // Section frame — subtle border, darker fill
            let section_frame = egui::Frame::default();
                // .fill(egui::Color32::from_rgb(8, 8, 12))
                // .stroke(egui::Stroke::new(
                //     1.0,
                //     egui::Color32::from_rgba_unmultiplied(255, 255, 255, 80),
                // ))
                // .rounding(egui::Rounding::same(8.0))
                // .inner_margin(egui::Margin::symmetric(6.0, 8.0));

            section_frame.show(ui, |ui| {
                ui.vertical(|ui| {
                    if !has_history || history_count == 0 {
                        // No sessions — show single muted gray message
                        let is_row_cursor = section_focused && sub_cursor == 0;
                        render_bracket_row(ui, row_h, "No sessions", is_row_cursor, true);
                    } else {
                        // Has sessions — show 2 rows
                        ui.spacing_mut().item_spacing.y = row_spacing;

                        // ── Row 0: "All sessions..."
                        // Show count if sessions exist
                        let all_label = if has_history && history_count > 0 {
                            format!("All sessions... ({})", history_count)
                        } else {
                            "All sessions...".to_string()
                        };
                        let is_row_cursor = section_focused && sub_cursor == 0;
                        render_bracket_row(ui, row_h, &all_label, is_row_cursor, false);

                        ui.add_space(row_spacing);

                        // ── Row 1: Last session
                        let last_name = if has_history {
                            rpc.session_history()
                                .first()
                                .map(|e| e.display_name().to_string())
                                .unwrap_or_else(|| "Last session".to_string())
                        } else {
                            "(none)".to_string()
                        };
                        let is_row_cursor = section_focused && sub_cursor == 1;
                        render_bracket_row(ui, row_h, &last_name, is_row_cursor, false);
                    }
                });
            });
        });

        ui.add_space(SECTION_SPACING_Y);
    }

    // ─ New Session button ────────────────────────────────────────────────

    fn draw_new_session_button(&self, ui: &mut egui::Ui, focused: DashboardSection) {
        let new_session_focused = focused == DashboardSection::NewSession;

        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), NEW_SESSION_BTN_SIZE),
            egui::Sense::hover(),
        );

        let painter = ui.painter();

        // Bracket color and + color depend on focus
        let bracket_color = if new_session_focused { ACCENT_YELLOW } else { DIM };
        let plus_color = if new_session_focused { ACCENT } else { WHITE };
        let bracket_stroke = egui::Stroke::new(NEW_SESSION_BTN_BORDER_W, bracket_color);

        let bracket_h = NEW_SESSION_BTN_SIZE * 0.6;
        let bracket_w = 3.0;
        let bracket_indent = NEW_SESSION_BTN_SIZE * 0.15;

        // Left [
        let left_x = rect.min.x + bracket_indent;
        let left_top = rect.center().y - bracket_h / 2.0;
        let left_bottom = rect.center().y + bracket_h / 2.0;

        painter.line_segment([egui::pos2(left_x, left_top), egui::pos2(left_x, left_bottom)], bracket_stroke);
        painter.line_segment([egui::pos2(left_x, left_top), egui::pos2(left_x + bracket_w, left_top)], bracket_stroke);
        painter.line_segment([egui::pos2(left_x, left_bottom), egui::pos2(left_x + bracket_w, left_bottom)], bracket_stroke);

        // Right ]
        let right_x = rect.max.x - bracket_indent;
        painter.line_segment([egui::pos2(right_x, left_top), egui::pos2(right_x, left_bottom)], bracket_stroke);
        painter.line_segment([egui::pos2(right_x, left_top), egui::pos2(right_x - bracket_w, left_top)], bracket_stroke);
        painter.line_segment([egui::pos2(right_x, left_bottom), egui::pos2(right_x - bracket_w, left_bottom)], bracket_stroke);

        // + symbol centered
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(NEW_SESSION_BTN_PLUS_SIZE),
            plus_color,
        );
    }
}

// ─ helpers ─────────────────────────────────────────────────────────────

/// Render a single row with [ ] brackets styling.
/// If muted=true, the text is displayed in DIM gray (for empty states like "No sessions").
/// Uses painter.galley() with 2-line wrapping and ellipsis overflow.
fn render_bracket_row(
    ui: &mut egui::Ui,
    row_h: f32,
    text: &str,
    is_cursor: bool,
    muted: bool,
) {
    let text_color = if is_cursor {
        ACCENT
    } else if muted {
        DIM
    } else {
        WHITE
    };
    let bracket_color = if is_cursor { ACCENT_YELLOW } else { DIM };

    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_h),
        egui::Sense::hover(),
    );

    let painter = ui.painter();

    // [ ] brackets
    let stroke = egui::Stroke::new(SESSION_ROW_BORDER_W_NORMAL, bracket_color);
    let w = 3.0;
    let h = row_h * 0.7;
    let y_top = rect.center().y - h / 2.0;
    let y_bot = rect.center().y + h / 2.0;
    let indent = 4.0;

    // Left [
    let lx = rect.min.x + indent;
    painter.line_segment([egui::pos2(lx, y_top), egui::pos2(lx, y_bot)], stroke);
    painter.line_segment([egui::pos2(lx, y_top), egui::pos2(lx + w, y_top)], stroke);
    painter.line_segment([egui::pos2(lx, y_bot), egui::pos2(lx + w, y_bot)], stroke);

    // Right ]
    let rx = rect.max.x - indent;
    painter.line_segment([egui::pos2(rx, y_top), egui::pos2(rx, y_bot)], stroke);
    painter.line_segment([egui::pos2(rx, y_top), egui::pos2(rx - w, y_top)], stroke);
    painter.line_segment([egui::pos2(rx, y_bot), egui::pos2(rx - w, y_bot)], stroke);

    // Text via painter.galley() — wrapping into available space
    let pad = 18.0;
    let text_max_w = (rect.width() - 2.0 * pad).max(40.0);
    let text_font = egui::FontId::proportional(FONT_BODY);
    let job = egui::text::LayoutJob::simple(
        text.to_string(),
        text_font,
        text_color,
        text_max_w,
    );
    let job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: text_max_w,
            max_rows: 2,
            break_anywhere: true,
            overflow_character: Some('…'),
        },
        ..job
    };
    let text_galley = ui.fonts(|f| f.layout_job(job));

    let text_pos = egui::pos2(rect.min.x + pad, rect.min.y + 4.0);
    painter.galley(text_pos, text_galley, egui::Color32::WHITE);
}
