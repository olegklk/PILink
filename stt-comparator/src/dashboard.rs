// PI Link — Dashboard mode.
//
// Full-screen layout with focusable sections:
//   - Model name       (A → ModelSelector)
//   - Session list     (A → load session)
//   - New session [+]  (A → NewSession)
//
// Session list styling:
//   - Background: BLACK
//   - Unfocused session: dashed border, white font
//   - Focused session: solid yellow border, cyan font
//
// B = exit app.
// D-pad Up/Down moves focus between items.

use eframe::egui;

use crate::hint_bar::{self, HintBar};
use crate::screen_header::ScreenHeader;
use crate::session::PiRpcClient;
use crate::theme::*;

// ── Focusable section indices ───────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashboardSection {
    ModelName,
    SessionList,
    NewSession,
}

// ── Dashboard state ─────────────────────────────────────────────────────

pub struct Dashboard {
    focused: usize,
    /// Cursor position within the session list.
    session_cursor: usize,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            focused: 1, // Start on session list
            session_cursor: 0,
        }
    }

    pub fn focused_section(&self, has_history: bool) -> DashboardSection {
        let sections = visible_sections(has_history);
        sections[self.focused.min(sections.len().saturating_sub(1))]
    }

    pub fn focus_up(&mut self, has_history: bool) -> bool {
        if self.focused_section(has_history) == DashboardSection::SessionList {
            if self.session_cursor > 0 {
                self.session_cursor -= 1;
                return true;
            }
        }
        if self.focused > 0 {
            self.focused -= 1;
            true
        } else {
            false
        }
    }

    pub fn focus_down(&mut self, has_history: bool) -> bool {
        let max = visible_sections(has_history).len();
        if self.focused + 1 < max { self.focused += 1; true } else { false }
    }

    /// Navigate within session list — returns true if handled.
    pub fn session_list_up(&mut self, _count: usize) -> bool {
        if self.session_cursor > 0 {
            self.session_cursor -= 1;
            return true;
        }
        false
    }

    pub fn session_list_down(&mut self, count: usize) -> bool {
        if count > 0 && self.session_cursor + 1 < count {
            self.session_cursor += 1;
            return true;
        }
        false
    }

    pub fn session_cursor(&self) -> usize { self.session_cursor }

    pub fn reset_session_cursor(&mut self) {
        self.session_cursor = 0;
    }

    // ── rendering ───────────────────────────────────────────────────────

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) {
        let has_history = rpc.has_history();
        let focused = self.focused_section(has_history);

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
                ui.add_space(SECTION_SPACING_Y);

                // 2. Session list (ScrollArea with pure vertical layout)
                self.draw_session_list(ui, rpc, focused, ctx);

                // 3. New session button (right after the list, no extra spacing)
                self.draw_new_session_button(ui, focused);

                // 4. Hint bar at bottom (no extra space - fills remaining height)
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

    // ── Session list ─────────────────────────────────────────────────────
    //
    // Pure vertical layout inside a fixed-height ScrollArea.
    // No manual coordinate calculations — egui lays out rows automatically
    // using item_spacing.y, which we set to SESSION_ROW_SPACING.

    fn draw_session_list(
        &mut self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        focused: DashboardSection,
        ctx: &egui::Context,
    ) {
        let history = rpc.session_history();
        let count = history.len();

        if count == 0 {
            if rpc.has_session() {
                self.draw_active_session_card(ui, rpc, focused);
                return;
            }
            ui.label(
                egui::RichText::new("No sessions yet")
                    .color(DIM)
                    .size(FONT_BODY),
            );
            return;
        }

        // Clamp cursor
        if self.session_cursor >= count {
            self.session_cursor = count.saturating_sub(1);
        }

        let list_focused = focused == DashboardSection::SessionList;

        // Use all available space for the list (minus space for + button and HintBar at bottom)
        let list_h = ui.available_height() - NEW_SESSION_BTN_SIZE - HINT_BAR_RESERVED - SECTION_SPACING_Y;

        // ScrollArea with egui::Frame — frames auto-calculate height
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let cursor = self.session_cursor;

                for (idx, entry) in history.iter().enumerate() {
                    let is_cursor = list_focused && idx == cursor;
                    let is_active = rpc.current_session()
                        .map(|s| s.id.starts_with(&entry.id))
                        .unwrap_or(false);

                    // Text colors based on focus
                    let name_color = if is_cursor { ACCENT } else { WHITE };
                    let date_color = if is_cursor { ACCENT } else { DIM };

                    // egui::Frame — idiomatic bordered element
                    // Frame automatically accounts for stroke in allocation
                    let mut frame = egui::Frame::default()
                        .fill(egui::Color32::BLACK)
                        .rounding(egui::Rounding::same(SESSION_ROW_ROUNDING))
                        .inner_margin(egui::Margin::symmetric(
                            SESSION_ROW_PADDING,
                            SESSION_ROW_PADDING / 2.0,
                        ));

                    // Stroke depends on focus
                    if is_cursor {
                        frame = frame.stroke(egui::Stroke::new(
                            SESSION_ROW_BORDER_FOCUS_W,
                            ACCENT_YELLOW,
                        ));
                    } else {
                        frame = frame.stroke(egui::Stroke::new(
                            SESSION_ROW_BORDER_W_NORMAL,
                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 100),
                        ));
                    }

                    // Show frame — Frame allocates space including stroke
                    let response = frame.show(ui, |ui| {
                        ui.set_min_width(ui.available_width());

                        ui.horizontal(|ui| {
                            let name = truncate_str(entry.display_name(), 40);
                            ui.label(
                                egui::RichText::new(&name)
                                    .color(name_color)
                                    .size(SESSION_ROW_FONT_SIZE)
                                    .strong(),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if is_active {
                                    let t = ctx.input(|i| i.time);
                                    let pulse = ((t * STATUS_PULSE_FREQ).sin() * 0.5 + 0.5) as f32;
                                    let pulse_col = egui::Color32::from_rgba_unmultiplied(
                                        STATUS_WORKING.r(),
                                        STATUS_WORKING.g(),
                                        STATUS_WORKING.b(),
                                        (pulse * STATUS_PULSE_ALPHA_MAX) as u8,
                                    );
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(STATUS_DOT_DIAMETER, STATUS_DOT_DIAMETER),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        STATUS_DOT_RADIUS,
                                        pulse_col,
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(entry.short_date())
                                        .color(date_color)
                                        .size(FONT_MICRO),
                                );
                            });
                        });
                    });

                    // Auto-scroll to keep cursor visible
                    if is_cursor {
                        ui.scroll_to_rect(response.response.rect, None);
                    }

                    // Add spacing between rows (not after the last one)
                    if idx < count - 1 {
                        ui.add_space(SESSION_ROW_SPACING);
                    }
                }
            });
    }

    /// Fallback: draw a single active session card when no history is loaded.
    fn draw_active_session_card(
        &self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        focused: DashboardSection,
    ) {
        if let Some(session) = rpc.current_session() {
            let session_focused = focused == DashboardSection::SessionList;
            let (status_col, _) = match session.status {
                crate::session::SessionStatus::Working => (STATUS_WORKING, STATUS_WORKING),
                crate::session::SessionStatus::WaitingUserInput => (STATUS_WAITING, STATUS_WAITING),
                crate::session::SessionStatus::Done => (STATUS_DONE, STATUS_DONE),
            };

            let section_frame = egui::Frame::default()
                .fill(egui::Color32::BLACK)
                .stroke(egui::Stroke::new(
                    if session_focused { SESSION_CARD_BORDER_W_FOCUS } else { SESSION_CARD_BORDER_W_NORMAL },
                    if session_focused { ACCENT_YELLOW } else { status_col },
                ))
                .rounding(egui::Rounding::same(SESSION_CARD_ROUNDING))
                .inner_margin(egui::Margin::same(SESSION_CARD_PADDING));

            section_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width().max(0.0));
                let title = truncate_two_lines(&session.title, SESSION_TITLE_MAX_CHARS);
                let text_color = if session_focused { ACCENT } else { WHITE };
                ui.label(
                    egui::RichText::new(&title)
                        .color(text_color)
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
                    ui.label(
                        egui::RichText::new(session.status.label())
                            .color(status_col)
                            .size(FONT_SMALL),
                    );
                });
            });
        }
    }

    // ─ New Session button ────────────────────────────────────────────────

    fn draw_new_session_button(&self, ui: &mut egui::Ui, focused: DashboardSection) {
        let new_session_focused = focused == DashboardSection::NewSession;

        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), NEW_SESSION_BTN_SIZE),
            egui::Sense::hover(),
        );

        let painter = ui.painter();
        
        // Bracket color depends on focus
        let bracket_color = if new_session_focused { ACCENT_YELLOW } else { DIM };
        let bracket_stroke = egui::Stroke::new(NEW_SESSION_BTN_BORDER_W, bracket_color);
        
        let bracket_h = NEW_SESSION_BTN_SIZE * 0.6; // brackets height
        let bracket_w = 3.0; // bracket thickness
        let bracket_indent = NEW_SESSION_BTN_SIZE * 0.15; // horizontal indent
        
        // Left bracket [ position
        let left_x = rect.min.x + bracket_indent;
        let left_top = rect.center().y - bracket_h / 2.0;
        let left_bottom = rect.center().y + bracket_h / 2.0;
        
        // Draw left bracket [
        painter.line_segment([
            egui::pos2(left_x, left_top),
            egui::pos2(left_x, left_bottom),
        ], bracket_stroke);
        painter.line_segment([
            egui::pos2(left_x, left_top),
            egui::pos2(left_x + bracket_w, left_top),
        ], bracket_stroke);
        painter.line_segment([
            egui::pos2(left_x, left_bottom),
            egui::pos2(left_x + bracket_w, left_bottom),
        ], bracket_stroke);
        
        // Right bracket ] position
        let right_x = rect.max.x - bracket_indent;
        
        // Draw right bracket ]
        painter.line_segment([
            egui::pos2(right_x, left_top),
            egui::pos2(right_x, left_bottom),
        ], bracket_stroke);
        painter.line_segment([
            egui::pos2(right_x, left_top),
            egui::pos2(right_x - bracket_w, left_top),
        ], bracket_stroke);
        painter.line_segment([
            egui::pos2(right_x, left_bottom),
            egui::pos2(right_x - bracket_w, left_bottom),
        ], bracket_stroke);
        
        // + symbol in center (smaller, not bold, cyan when focused)
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(NEW_SESSION_BTN_PLUS_SIZE),
            if new_session_focused { ACCENT } else { WHITE },
        );
    }
}

// ─ helpers ─────────────────────────────────────────────────────────────

fn visible_sections(has_history: bool) -> Vec<DashboardSection> {
    let mut sections = vec![DashboardSection::ModelName];
    if has_history {
        sections.push(DashboardSection::SessionList);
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

fn truncate_str(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", s)
    }
}

/// Draw a dashed rect: black fill + dashed border.
fn draw_dashed_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    fill: egui::Color32,
    stroke_color: egui::Color32,
    dash_len: f32,
    gap_len: f32,
    stroke_width: f32,
    rounding: f32,
) {
    painter.rect_filled(rect, egui::Rounding::same(rounding), fill);

    let r = rounding.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let stroke = egui::Stroke::new(stroke_width, stroke_color);

    draw_dashed_line(painter, egui::pos2(rect.min.x + r, rect.min.y), egui::pos2(rect.max.x - r, rect.min.y), stroke, dash_len, gap_len);
    draw_dashed_line(painter, egui::pos2(rect.max.x, rect.min.y + r), egui::pos2(rect.max.x, rect.max.y - r), stroke, dash_len, gap_len);
    draw_dashed_line(painter, egui::pos2(rect.max.x - r, rect.max.y), egui::pos2(rect.min.x + r, rect.max.y), stroke, dash_len, gap_len);
    draw_dashed_line(painter, egui::pos2(rect.min.x, rect.max.y - r), egui::pos2(rect.min.x, rect.min.y + r), stroke, dash_len, gap_len);

    if r > 2.0 {
        let steps = 8;
        for corner in 0..4 {
            let center = match corner {
                0 => egui::pos2(rect.min.x + r, rect.min.y + r),
                1 => egui::pos2(rect.max.x - r, rect.min.y + r),
                2 => egui::pos2(rect.max.x - r, rect.max.y - r),
                3 => egui::pos2(rect.min.x + r, rect.max.y - r),
                _ => unreachable!(),
            };
            let start_angle = corner as f32 * std::f32::consts::FRAC_PI_2;
            for i in 0..steps {
                let a0 = start_angle + std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
                let a1 = start_angle + std::f32::consts::FRAC_PI_2 * (i + 1) as f32 / steps as f32;
                let p0 = egui::pos2(center.x + r * a0.cos(), center.y + r * a0.sin());
                let p1 = egui::pos2(center.x + r * a1.cos(), center.y + r * a1.sin());
                painter.line_segment([p0, p1], stroke);
            }
        }
    }
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    stroke: egui::Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let total_len = (dx * dx + dy * dy).sqrt();
    if total_len < 1.0 { return; }

    let dir = egui::vec2(dx / total_len, dy / total_len);
    let cycle = dash_len + gap_len;
    let mut t = 0.0;

    while t < total_len {
        let dash_end = (t + dash_len).min(total_len);
        let p0 = egui::pos2(from.x + dir.x * t, from.y + dir.y * t);
        let p1 = egui::pos2(from.x + dir.x * dash_end, from.y + dir.y * dash_end);
        painter.line_segment([p0, p1], stroke);
        t += cycle;
    }
}
