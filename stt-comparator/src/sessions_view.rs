// PI Link — Sessions view mode (a separate screen with session history).
//
// Shows all sessions for the current project as a CursorList.
// Each row displays:
//   - Session name (truncated with ...)
//   - Cost + date on second line
//
// Uses CursorList with arrow cursor (→) styling.

use crate::cursor_list::CursorList;
use crate::hint_bar::{self, HintBar};
use crate::screen_header::ScreenHeader;
use crate::session::{PiRpcClient, SessionEntry};
use crate::theme::*;
use eframe::egui;

pub struct SessionsView;

impl SessionsView {
    /// Draw the full-screen sessions list.
    pub fn draw(list: &mut CursorList, ctx: &egui::Context, rpc: &PiRpcClient) {
        let history = rpc.session_history();
        let count = history.len();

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
                let content_h = ui.available_height() - HINT_BAR_RESERVED;

                ScreenHeader::new("Sessions").draw(ui, rpc);
                ui.add_space(SECTION_SPACING_Y);

                let list_h = content_h - HINT_BAR_HEIGHT - SECTION_SPACING_Y * 2.0;

                if count == 0 {
                    ui.allocate_ui(
                        egui::vec2(ui.available_width().max(0.0), list_h.max(0.0)),
                        |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(list_h / 3.0);
                                ui.label(
                                    egui::RichText::new("No sessions yet")
                                        .color(DIM)
                                        .size(FONTS.ui.main_size()),
                                );
                            });
                        },
                    );
                } else {
                    list.draw::<SessionEntry>(
                        ui,
                        history,
                        list_h,
                        SESSION_ROW_SPACING,
                        |ui, _idx, entry, is_cursor| {
                            render_session_row(ui, entry, is_cursor);
                        },
                    );
                }

                // Push HintBar to panel bottom
                let remaining = (ui.available_height() - HINT_BAR_RESERVED).max(0.0);
                if remaining > 0.0 {
                    ui.add_space(remaining);
                }

                // Bottom hint bar
                HintBar::show_from_slice(ui, &hint_bar::hint_sessions());
            });
    }
}

/// Render a single session row with two lines:
///   - Line 1: cursor arrow + session name (truncated with ...)
///   - Line 2: cost + date (colored based on focus)
///
/// Uses arrow cursor (→) for focus styling.
fn render_session_row(ui: &mut egui::Ui, entry: &SessionEntry, is_cursor: bool) {
    // Reserve space for the arrow indicator to prevent layout shift
    let arrow_width = FONTS.ui.main_size() * 2.0; // "→ " width

    // --- Line 1: cursor arrow + session name (truncated with ...) ---
    let name_color = if is_cursor { ACCENT } else { WHITE };
    let name = entry.display_name();

    // Calculate available width for name (after arrow)
    let avail_w = ui.available_width().max(0.0);
    let name_max_w = (avail_w - arrow_width).max(40.0);

    // Use painter.galley() for proper ellipsis truncation
    // Row height: top_padding + line1 (main_size) + gap + line2 (dim_size) + bottom_padding
    let top_pad = 4.0;
    let line_gap = 4.0;
    let bottom_pad = 4.0;
    let row_h = top_pad + FONTS.ui.main_size() + line_gap + FONTS.ui.dim_size() + bottom_pad;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, row_h), egui::Sense::hover());

    let painter = ui.painter();

    // Draw arrow indicator
    if is_cursor {
        painter.text(
            egui::pos2(rect.min.x, rect.min.y + top_pad),
            egui::Align2::LEFT_TOP,
            "→ ",
            egui::FontId::proportional(FONTS.ui.main_size()),
            ACCENT,
        );
    }

    // Session name with ellipsis overflow
    let name_font = FONTS.ui.main_font_id();
    let name_job =
        egui::text::LayoutJob::simple(name.to_string(), name_font, name_color, name_max_w);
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
    let name_x = rect.min.x + arrow_width;
    painter.galley(
        egui::pos2(name_x, rect.min.y + top_pad),
        name_galley,
        name_color,
    );

    // --- Line 2: cost + date (colored based on focus) ---
    let secondary_color = if is_cursor { ACCENT_YELLOW } else { DIM };
    let line2_y = rect.min.y + top_pad + FONTS.ui.main_size() + line_gap;

    // Cost (left side)
    let cost_str = if entry.total_cost > 0.0 {
        format!("${:.2}", entry.total_cost)
    } else {
        String::new()
    };
    if !cost_str.is_empty() {
        painter.text(
            egui::pos2(rect.min.x + arrow_width, line2_y),
            egui::Align2::LEFT_TOP,
            &cost_str,
            egui::FontId::proportional(FONTS.ui.dim_size()),
            secondary_color,
        );
    }

    // Date (right side)
    let date_str = entry.short_date();
    painter.text(
        egui::pos2(rect.max.x, line2_y),
        egui::Align2::RIGHT_TOP,
        &date_str,
        egui::FontId::proportional(FONTS.ui.dim_size()),
        secondary_color,
    );
}
