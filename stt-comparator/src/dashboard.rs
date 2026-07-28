// PI Link — Dashboard mode.
//
// Full-screen layout with focusable sections:
//   - Model name       (A → ModelSelector)
//   - Session list     (A → load session)
//   - New session [+]  (A → NewSession)
//
// Session list styling:
//   - Background: BLACK (no fill color)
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
    /// Cursor position within the session list (when SessionList is focused).
    session_cursor: usize,
    /// Scroll offset for the session list (in pixels, top of visible area).
    session_scroll: f32,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            focused: 1, // Start on session list
            session_cursor: 0,
            session_scroll: 0.0,
        }
    }

    pub fn focused_section(&self, has_history: bool) -> DashboardSection {
        let sections = visible_sections(has_history);
        sections[self.focused.min(sections.len().saturating_sub(1))]
    }

    pub fn focus_up(&mut self, has_history: bool) -> bool {
        if self.focused_section(has_history) == DashboardSection::SessionList {
            // Navigate within the session list
            if self.session_cursor > 0 {
                self.session_cursor -= 1;
                return true;
            }
            // At top of list → move to ModelName
        }
        if self.focused > 0 {
            self.focused -= 1;
            true
        } else {
            false
        }
    }

    pub fn focus_down(&mut self, has_history: bool) -> bool {
        let sections = visible_sections(has_history);
        if self.focused_section(has_history) == DashboardSection::SessionList {
            // We need history count — use a helper
            // For now, just move to next section if at bottom
            // (will be refined in draw code with actual count)
        }
        if self.focused + 1 < sections.len() {
            self.focused += 1;
            true
        } else {
            false
        }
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

    /// Get the currently selected session index in the list.
    pub fn session_cursor(&self) -> usize {
        self.session_cursor
    }

    /// Reset cursor to 0 (e.g. after project change).
    pub fn reset_session_cursor(&mut self) {
        self.session_cursor = 0;
        self.session_scroll = 0.0;
    }

    // ─ rendering ───────────────────────────────────────────────────────

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) -> Option<DashboardSection> {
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

                // 2. Session list
                self.draw_session_list(ui, rpc, focused, ctx);
                ui.add_space(SECTION_SPACING_Y);

                // 3. New session button
                self.draw_new_session_button(ui, focused);

                // 4. Push cursor to the bottom, then render HintBar
                let remaining = ui.available_height() - HINT_BAR_RESERVED;
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }
                HintBar::show_from_slice(ui, &hint_bar::hint_navigate());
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

        let title_col = if focused == DashboardSection::ModelName { ACCENT_YELLOW } else { WHITE };
        ScreenHeader::new(&model_text)
            .title_color(title_col)
            .trailing_text(&tokens_text, WHITE)
            .draw(ui, rpc);
    }

    // ── Session list ─────────────────────────────────────────────────────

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
                // Active session — show it as a single card
                self.draw_active_session_card(ui, rpc, focused);
                return;
            }
            // No sessions at all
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

        // Calculate visible rows
        let row_h = SESSION_ROW_HEIGHT;
        let spacing = SESSION_ROW_SPACING;
        let available_h = ui.available_height().min(SESSION_LIST_MAX_H);
        let visible_rows = ((available_h + spacing) / (row_h + spacing)).floor() as usize;
        let visible_rows = visible_rows.max(1).min(count);

        // Auto-scroll to keep cursor visible
        if self.session_cursor as f32 * (row_h + spacing) < self.session_scroll {
            self.session_scroll = self.session_cursor as f32 * (row_h + spacing);
        }
        let cursor_bottom = (self.session_cursor + 1) as f32 * (row_h + spacing) - spacing;
        if cursor_bottom > self.session_scroll + visible_rows as f32 * (row_h + spacing) {
            self.session_scroll = cursor_bottom - visible_rows as f32 * (row_h + spacing) + spacing;
        }

        // Draw session rows in a vertical layout
        ui.allocate_ui(egui::vec2(ui.available_width(), visible_rows as f32 * (row_h + spacing) - spacing), |ui| {
            ui.set_min_width(ui.available_width());

            for (idx, entry) in history.iter().enumerate() {
                let y_offset = idx as f32 * (row_h + spacing) - self.session_scroll;
                let is_visible = y_offset + row_h >= 0.0 && y_offset < session_list_visible_h(visible_rows, row_h, spacing);

                if !is_visible { continue; }

                let is_cursor = list_focused && idx == self.session_cursor;
                let is_active = rpc.current_session()
                    .map(|s| s.id.starts_with(&entry.id))
                    .unwrap_or(false);

                // Position this row
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_h),
                    egui::Sense::hover(),
                );

                // Draw the border and background manually
                let border_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), row_h));

                if is_cursor {
                    // Focused: solid yellow border, black background
                    ui.painter().rect(
                        border_rect,
                        egui::Rounding::same(SESSION_ROW_ROUNDING),
                        egui::Color32::BLACK,
                        egui::Stroke::new(SESSION_ROW_BORDER_FOCUS_W, ACCENT_YELLOW),
                    );
                } else {
                    // Unfocused: dashed white border, black background
                    draw_dashed_rect(
                        ui.painter(),
                        border_rect,
                        egui::Color32::BLACK,
                        WHITE,
                        SESSION_ROW_BORDER_DASH,
                        SESSION_ROW_BORDER_DASH_GAP,
                        SESSION_ROW_BORDER_W_NORMAL,
                        SESSION_ROW_ROUNDING,
                    );
                }

                // Text layout inside the row
                let text_rect = border_rect.shrink(SESSION_ROW_PADDING);
                let date_text = entry.short_date();
                let name_text = entry.display_name();
                let text_color = if is_cursor { ACCENT } else { WHITE };

                // Date on the right, name on the left
                let _ = ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(text_rect),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(name_text)
                                    .color(text_color)
                                    .size(SESSION_ROW_FONT_SIZE)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if is_active {
                                    // Pulsing dot for active session
                                    let t = ctx.input(|i| i.time);
                                    let pulse = ((t * STATUS_PULSE_FREQ).sin() * 0.5 + 0.5) as f32;
                                    let pulse_col = egui::Color32::from_rgba_unmultiplied(
                                        STATUS_WORKING.r(), STATUS_WORKING.g(), STATUS_WORKING.b(),
                                        (pulse * STATUS_PULSE_ALPHA_MAX) as u8,
                                    );
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(STATUS_DOT_DIAMETER, STATUS_DOT_DIAMETER),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(dot_rect.center(), STATUS_PULSE_RADIUS, pulse_col);
                                }
                                ui.label(
                                    egui::RichText::new(&date_text)
                                        .color(if is_cursor { ACCENT } else { DIM })
                                        .size(FONT_MICRO),
                                );
                            });
                        });
                    },
                );

                // Add spacing after this row (but not after the last one)
                if idx < count - 1 {
                    ui.add_space(spacing);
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

    // ─ New Session button (small square, left-aligned) ─────────────────

    fn draw_new_session_button(&self, ui: &mut egui::Ui, focused: DashboardSection) {
        let new_session_focused = focused == DashboardSection::NewSession;

        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            let ns_frame = egui::Frame::default()
                .fill(egui::Color32::BLACK)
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

// ─ helpers ─────────────────────────────────────────────────────────────

fn visible_sections(has_history: bool) -> Vec<DashboardSection> {
    let mut sections = vec![DashboardSection::ModelName];
    if has_history {
        sections.push(DashboardSection::SessionList);
    }
    sections.push(DashboardSection::NewSession);
    sections
}

fn session_list_visible_h(visible_rows: usize, row_h: f32, spacing: f32) -> f32 {
    visible_rows as f32 * (row_h + spacing) - spacing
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
    // Fill background
    painter.rect_filled(rect, egui::Rounding::same(rounding), fill);

    // Draw dashed border by walking each edge
    let r = rounding.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let stroke = egui::Stroke::new(stroke_width, stroke_color);

    // Top edge: left→right
    draw_dashed_line(painter, egui::pos2(rect.min.x + r, rect.min.y), egui::pos2(rect.max.x - r, rect.min.y), stroke, dash_len, gap_len);
    // Right edge: top→bottom
    draw_dashed_line(painter, egui::pos2(rect.max.x, rect.min.y + r), egui::pos2(rect.max.x, rect.max.y - r), stroke, dash_len, gap_len);
    // Bottom edge: right→left
    draw_dashed_line(painter, egui::pos2(rect.max.x - r, rect.max.y), egui::pos2(rect.min.x + r, rect.max.y), stroke, dash_len, gap_len);
    // Left edge: bottom→top
    draw_dashed_line(painter, egui::pos2(rect.min.x, rect.max.y - r), egui::pos2(rect.min.x, rect.min.y + r), stroke, dash_len, gap_len);

    // Corner arcs (4 small arcs)
    if r > 2.0 {
        let steps = 8;
        for corner in 0..4 {
            let center = match corner {
                0 => egui::pos2(rect.min.x + r, rect.min.y + r), // top-left
                1 => egui::pos2(rect.max.x - r, rect.min.y + r), // top-right
                2 => egui::pos2(rect.max.x - r, rect.max.y - r), // bottom-right
                3 => egui::pos2(rect.min.x + r, rect.max.y - r), // bottom-left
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

/// Draw a dashed line between two points.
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
