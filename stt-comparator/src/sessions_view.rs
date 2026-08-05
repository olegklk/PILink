// PI Link — Sessions view mode (a separate screen with session history).
//
// Shows recent sessions for the current project:
//   - Last 5 sessions (newest first)
//   - "+New Session" button
//   - "All Sessions (NN)" if more than 5
//
// Uses arrow cursor (→) like ProjectSelector.

use eframe::egui;
use crate::hint_bar::{self, HintBar};
use crate::screen_header::ScreenHeader;
use crate::session::{PiRpcClient, SessionEntry};
use crate::theme::*;

/// Maximum number of recent sessions shown before "All Sessions (NN)".
pub const MAX_RECENT_SESSIONS: usize = 5;

pub struct SessionsView;

impl SessionsView {
    /// Draw the full-screen sessions list.
    ///
    /// Returns the selected action:
    ///   - Some(SessionAction::Open(idx)) — open session at index in full history
    ///   - Some(SessionAction::NewSession) — create new session
    ///   - Some(SessionAction::AllSessions) — show all sessions (future)
    ///   - None — no action
    pub fn draw(
        cursor: &mut usize,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) -> Option<SessionAction> {
        let history = rpc.session_history();
        let count = history.len();

        // Calculate total items: sessions (up to MAX_RECENT_SESSIONS) + "+New Session" + optional "All Sessions"
        let visible_sessions = count.min(MAX_RECENT_SESSIONS);
        let has_all_sessions = count > MAX_RECENT_SESSIONS;
        let total_items = visible_sessions + 1 + if has_all_sessions { 1 } else { 0 };

        // Clamp cursor
        *cursor = (*cursor).min(total_items.saturating_sub(1));

        let action: Option<SessionAction> = None;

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
                ScreenHeader::new("Sessions").draw(ui, rpc);
                ui.add_space(SECTION_SPACING_Y);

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
                                if count == 0 {
                                    // No sessions yet — only "+New Session" shown
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new("No sessions yet")
                                            .color(DIM)
                                            .size(FONTS.ui.main_size()),
                                    );
                                    ui.add_space(4.0);

                                    let col = if *cursor == 0 { ACCENT } else { MUTED };
                                    let prefix = if *cursor == 0 { "→ " } else { "" };
                                    let resp = ui.horizontal(|ui| {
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
                                            egui::RichText::new("+New Session")
                                                .color(col)
                                                .size(FONTS.ui.main_size())
                                                .strong(),
                                        );
                                    });
                                    if *cursor == 0 {
                                        resp.response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                } else {
                                    let row_spacing = 4.0;

                                    // Render recent sessions (newest first)
                                    for (i, entry) in history.iter().take(MAX_RECENT_SESSIONS).enumerate() {
                                        let is_cursor = i == *cursor;
                                        let resp = render_session_row(ui, entry, is_cursor);
                                        if is_cursor {
                                            resp.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        if i < visible_sessions - 1 || has_all_sessions || true {
                                            ui.add_space(row_spacing);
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
                                    let new_session_idx = visible_sessions;
                                    let is_cursor = *cursor == new_session_idx;
                                    let col = if is_cursor { ACCENT } else { MUTED };
                                    let prefix = if is_cursor { "→ " } else { "" };
                                    let resp = ui.horizontal(|ui| {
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
                                            egui::RichText::new("+New Session")
                                                .color(col)
                                                .size(FONTS.ui.main_size())
                                                .strong(),
                                        );
                                    });
                                    if is_cursor {
                                        resp.response.scroll_to_me(Some(egui::Align::Center));
                                    }

                                    // "All Sessions (NN)" if more than MAX_RECENT_SESSIONS
                                    if has_all_sessions {
                                        ui.add_space(row_spacing);
                                        let all_idx = visible_sessions + 1;
                                        let is_cursor = *cursor == all_idx;
                                        let col = if is_cursor { ACCENT } else { MUTED };
                                        let prefix = if is_cursor { "→ " } else { "" };
                                        let resp = ui.horizontal(|ui| {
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
                                                egui::RichText::new(format!("All Sessions ({})", count))
                                                    .color(col)
                                                    .size(FONTS.ui.main_size())
                                                    .strong(),
                                            );
                                        });
                                        if is_cursor {
                                            resp.response.scroll_to_me(Some(egui::Align::Center));
                                        }
                                    }
                                }
                            });
                    },
                );

                // Push HintBar to panel bottom
                let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                // Bottom hint bar
                HintBar::show_from_slice(ui, &hint_bar::hint_sessions());
            });

        action
    }
}

/// Action returned from SessionsView::draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// Open session at index in full history.
    Open(usize),
    /// Create new session.
    NewSession,
    /// Show all sessions (future feature).
    AllSessions,
}

/// Render a single session row with two lines:
///   - Line 1: session name (one line)
///   - Line 2: token usage + date
///
/// Uses arrow cursor (→) for focus styling like ProjectSelector.
fn render_session_row(ui: &mut egui::Ui, entry: &SessionEntry, is_cursor: bool) -> egui::Response {
    let text_color = if is_cursor { ACCENT } else { WHITE };
    let date_color = if is_cursor { ACCENT } else { DIM };
    let tokens_color = if is_cursor { ACCENT } else { DIM };

    // --- Line 1: cursor arrow + session name ---
    let prefix = if is_cursor { "→ " } else { "" };
    let col = if is_cursor { ACCENT } else { WHITE };
    let name = entry.display_name();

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
                .color(text_color)
                .size(FONTS.ui.main_size())
                .strong(),
        );
    });

    // --- Line 2: Token usage + date (indented to align with name) ---
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Indent to align with the name (after cursor arrow only)
        ui.add_space(if is_cursor { FONTS.ui.main_size() } else { 0.0 });

        // Cost (left side)
        let cost_str = if entry.total_cost > 0.0 {
            format!("${:.2}", entry.total_cost)
        } else {
            String::new()
        };
        if !cost_str.is_empty() {
            ui.label(
                egui::RichText::new(&cost_str)
                    .color(tokens_color)
                    .size(FONTS.ui.dim_size()),
            );
        }

        // Push date to the right
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let date_str = entry.short_date();
            ui.label(
                egui::RichText::new(date_str)
                    .color(date_color)
                    .size(FONTS.ui.dim_size()),
            );
        });
    });

    row1_resp.response
}
