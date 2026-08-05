// PI Link — Dashboard mode.
//
// Full-screen layout with focusable sections:
//   1. Model name       (A → ModelSelector)
//   2. Sessions section (last 5 sessions + "+New Session")
//
// Tab cycles focus through sections (Model → Sessions → Model).
// Up/Down navigate within sessions list.
//
// Session items use arrow cursor (→) styling:
//   - Not focused: white text, dim secondary line
//   - Focused: cyan text, yellow secondary line

use eframe::egui;

use crate::hint_bar::{self, HintBar};
use crate::screen_header::ScreenHeader;
use crate::session::{PiRpcClient, SessionEntry};
use crate::theme::*;

/// Maximum number of recent sessions shown in Dashboard.
pub const DASHBOARD_MAX_SESSIONS: usize = 5;

// ── Focusable section indices ───────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardSection {
    ModelName,
    Sessions,      // cursor within recent sessions list + "+New Session"
}

// ── Dashboard state ─────────────────────────────────────────────────────

pub struct Dashboard {
    focused: usize,
    /// Cursor position within sessions section (0..visible_count).
    /// visible_count = min(history_count, DASHBOARD_MAX_SESSIONS) + 1 (for "+New Session")
    session_cursor: usize,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            focused: 1, // Start on sessions section
            session_cursor: 0,
        }
    }

    pub fn focused_section(&self) -> DashboardSection {
        if self.focused == 0 {
            DashboardSection::ModelName
        } else {
            DashboardSection::Sessions
        }
    }

    /// Cycle focus forward: Model → Sessions → Model (Tab key).
    pub fn cycle_focus(&mut self) {
        self.focused = (self.focused + 1) % 2;
    }

    /// Get the visible session count (for cursor bounds).
    fn visible_session_count(&self, history_count: usize) -> usize {
        let recent = history_count.min(DASHBOARD_MAX_SESSIONS);
        let has_all_sessions = history_count > DASHBOARD_MAX_SESSIONS;
        recent + (if has_all_sessions { 1 } else { 0 }) + 1 // +1 for "+New Session"
    }

    /// Move focus up — handles boundary crossing.
    pub fn focus_up(&mut self, history_count: usize) {
        match self.focused_section() {
            DashboardSection::Sessions => {
                if self.session_cursor > 0 {
                    self.session_cursor -= 1;
                } else {
                    // At top of sessions → go to ModelName
                    self.focused = 0;
                }
            }
            DashboardSection::ModelName => {
                // At top, go to sessions at bottom
                self.focused = 1;
                self.session_cursor = self.visible_session_count(history_count).saturating_sub(1);
            }
        }
    }

    /// Move focus down — handles boundary crossing.
    pub fn focus_down(&mut self, history_count: usize) {
        match self.focused_section() {
            DashboardSection::ModelName => {
                self.focused = 1;
                self.session_cursor = 0;
            }
            DashboardSection::Sessions => {
                let max_cursor = self.visible_session_count(history_count).saturating_sub(1);
                if self.session_cursor < max_cursor {
                    self.session_cursor += 1;
                } else {
                    // At bottom of sessions → go to ModelName
                    self.focused = 0;
                }
            }
        }
    }

    /// Get the current session cursor position.
    pub fn session_cursor(&self) -> usize {
        self.session_cursor
    }

    /// Set the session cursor (e.g., when entering SessionsView).
    pub fn set_session_cursor(&mut self, cursor: usize) {
        self.session_cursor = cursor;
    }

    // ── rendering ───────────────────────────────────────────────────────

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) {
        let focused = self.focused_section();
        let history_count = rpc.session_history().len();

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

                // 2. Sessions section (scrollable list)
                self.draw_sessions_section(ui, rpc, focused, history_count);

                // 3. Push HintBar to panel bottom
                let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                // 4. Bottom hint bar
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

        let title_col = if focused == DashboardSection::ModelName { ACCENT_YELLOW } else { WHITE };
        ScreenHeader::new(&model_text)
            .title_color(title_col)
            .draw(ui, rpc);
    }

    // ── Sessions section ────────────────────────────────────────────────
    //
    // Shows last DASHBOARD_MAX_SESSIONS sessions (newest first) + "+New Session".
    // Uses arrow cursor (→) styling.

    fn draw_sessions_section(
        &mut self,
        ui: &mut egui::Ui,
        rpc: &PiRpcClient,
        focused: DashboardSection,
        history_count: usize,
    ) {
        let section_focused = focused == DashboardSection::Sessions;
        let visible_sessions = history_count.min(DASHBOARD_MAX_SESSIONS);
        let has_all_sessions = history_count > DASHBOARD_MAX_SESSIONS;
        let total_items = visible_sessions + (if has_all_sessions { 1 } else { 0 }) + 1; // +1 for "+New Session"

        // Clamp cursor
        self.session_cursor = self.session_cursor.min(total_items.saturating_sub(1));
        let cursor = self.session_cursor;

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
                        if history_count == 0 {
                            // No sessions yet — only "+New Session" shown
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new("No sessions yet")
                                    .color(DIM)
                                    .size(FONTS.ui.main_size()),
                            );
                            ui.add_space(4.0);

                            let is_cursor = section_focused && cursor == 0;
                            let resp = render_new_session_row(ui, is_cursor);
                            if is_cursor {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                        } else {
                            let row_spacing = 4.0;
                            let history = rpc.session_history();

                            // Render recent sessions (newest first)
                            for (i, entry) in history.iter().take(DASHBOARD_MAX_SESSIONS).enumerate() {
                                let is_cursor = section_focused && cursor == i;
                                let resp = render_session_row(ui, entry, is_cursor);
                                if is_cursor {
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                ui.add_space(row_spacing);
                            }

                            // "All Sessions (NN)" if more than DASHBOARD_MAX_SESSIONS
                            if has_all_sessions {
                                ui.add_space(row_spacing);
                                let all_sessions_idx = visible_sessions;
                                let is_cursor = section_focused && cursor == all_sessions_idx;
                                let resp = render_all_sessions_row(ui, history_count, is_cursor);
                                if is_cursor {
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                            }

                            // Separator before "+New Session"
                            ui.add_space(row_spacing);
                            let avail_w = ui.available_width().max(0.0);
                            ui.painter().hline(
                                ui.cursor().min.x..=(ui.cursor().min.x + avail_w),
                                ui.cursor().min.y,
                                egui::Stroke::new(1.0, DIM),
                            );
                            ui.add_space(row_spacing);

                            // "+New Session" button
                            let new_session_idx = visible_sessions + (if has_all_sessions { 1 } else { 0 });
                            let is_cursor = section_focused && cursor == new_session_idx;
                            let resp = render_new_session_row(ui, is_cursor);
                            if is_cursor {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    });
            },
        );
    }
}

// ── Row rendering helpers ───────────────────────────────────────────────

/// Render a session row with arrow cursor styling.
/// Returns the response for scroll-to-me.
fn render_session_row(ui: &mut egui::Ui, entry: &SessionEntry, is_cursor: bool) -> egui::Response {
    // Reserve space for the arrow indicator to prevent layout shift
    let arrow_width = FONTS.ui.main_size() * 2.0; // "→ " width

    // --- Line 1: cursor arrow + session name (truncated with ...) ---
    let name_color = if is_cursor { ACCENT } else { WHITE };
    let name = entry.display_name();

    // Calculate available width for name (after arrow)
    let avail_w = ui.available_width().max(0.0);
    let name_max_w = (avail_w - arrow_width).max(40.0);

    let row1_resp = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Arrow indicator (always reserve space)
        if is_cursor {
            ui.label(
                egui::RichText::new("→ ")
                    .color(ACCENT)
                    .size(FONTS.ui.main_size())
                    .strong(),
            );
        } else {
            // Reserve same space with invisible text
            ui.label(
                egui::RichText::new("  ")
                    .size(FONTS.ui.main_size()),
            );
        }

        // Session name with ellipsis overflow
        let name_font = FONTS.ui.main_font_id();
        let name_job = egui::text::LayoutJob::simple(
            name.to_string(),
            name_font,
            name_color,
            name_max_w,
        );
        let name_job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping {
                max_width: name_max_w,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            },
            first_row_min_height: 0.0,
            ..name_job
        };
        let name_galley = ui.fonts(|f| f.layout_job(name_job));
        ui.label(egui::RichText::new(name).color(name_color).size(FONTS.ui.main_size()).strong());
        // Hide the actual label, use galley for proper truncation
        let _ = name_galley;
    });

    // --- Line 2: cost + date (indented, colored based on focus) ---
    let secondary_color = if is_cursor { ACCENT_YELLOW } else { DIM };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Indent to align with name (after arrow)
        ui.add_space(arrow_width);

        // Cost (left side)
        let cost_str = if entry.total_cost > 0.0 {
            format!("${:.2}", entry.total_cost)
        } else {
            String::new()
        };
        if !cost_str.is_empty() {
            ui.label(
                egui::RichText::new(&cost_str)
                    .color(secondary_color)
                    .size(FONTS.ui.dim_size()),
            );
        }

        // Push date to the right
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let date_str = entry.short_date();
            ui.label(
                egui::RichText::new(date_str)
                    .color(secondary_color)
                    .size(FONTS.ui.dim_size()),
            );
        });
    });

    row1_resp.response
}

/// Render the "+New Session" row.
fn render_new_session_row(ui: &mut egui::Ui, is_cursor: bool) -> egui::Response {
    let col = if is_cursor { ACCENT } else { MUTED };

    let resp = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Arrow indicator
        if is_cursor {
            ui.label(
                egui::RichText::new("→ ")
                    .color(ACCENT)
                    .size(FONTS.ui.main_size())
                    .strong(),
            );
        } else {
            ui.label(
                egui::RichText::new("  ")
                    .size(FONTS.ui.main_size()),
            );
        }

        ui.label(
            egui::RichText::new("+New Session")
                .color(col)
                .size(FONTS.ui.main_size())
                .strong(),
        );
    });

    resp.response
}

/// Render the "All Sessions (NN)" row.
fn render_all_sessions_row(ui: &mut egui::Ui, count: usize, is_cursor: bool) -> egui::Response {
    let col = if is_cursor { ACCENT } else { MUTED };

    let resp = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Arrow indicator
        if is_cursor {
            ui.label(
                egui::RichText::new("→ ")
                    .color(ACCENT)
                    .size(FONTS.ui.main_size())
                    .strong(),
            );
        } else {
            ui.label(
                egui::RichText::new("  ")
                    .size(FONTS.ui.main_size()),
            );
        }

        ui.label(
            egui::RichText::new(format!("All Sessions ({})", count))
                .color(col)
                .size(FONTS.ui.main_size())
                .strong(),
        );
    });

    resp.response
}
