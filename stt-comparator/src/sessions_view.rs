// PI Link — Sessions view mode (a separate screen with session history).
//
// Shows all sessions for the current project as a CursorList.
// Each row displays:
//   - Session preview (first message)
//   - Right: ISO date
//
// Uses CursorList with a custom render_row closure.

use eframe::egui;
use crate::cursor_list::CursorList;
use crate::screen_header::ScreenHeader;
use crate::session::{PiRpcClient, SessionEntry};
use crate::theme::*;

pub struct SessionsView;

impl SessionsView {
    /// Draw the full-screen sessions list.
    pub fn draw(
        list: &mut CursorList,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) -> () {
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
                                ui.label(egui::RichText::new("No sessions yet")
                                    .color(DIM)
                                    .size(FONT_BODY));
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
            });
    }
}

/// Render a single session row with two lines:
///   - Line 1: session name (one line)
///   - Line 2: token usage + date
///
/// Uses [ ] brackets for focus styling (no full frame border):
///   - Not focused: dim brackets, white text
///   - Focused: yellow brackets, cyan text
fn render_session_row(ui: &mut egui::Ui, entry: &SessionEntry, is_cursor: bool) {
    let text_color = if is_cursor { ACCENT } else { WHITE };
    let date_color = if is_cursor { ACCENT } else { DIM };
    let bracket_color = if is_cursor { ACCENT_YELLOW } else { DIM };
    let tokens_color = if is_cursor { ACCENT } else { DIM };

    // Allocate row area — increased height for 2-line layout
    let row_height = SESSION_ROW_HEIGHT * 1.5;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height),
        egui::Sense::hover(),
    );

    let painter = ui.painter();

    // Draw [ ] brackets
    draw_brackets(painter, rect, bracket_color);

    // Padding: left/right bracket insets + inner gap
    let pad = SESSION_ROW_PADDING + 18.0; // 18 for bracket width
    let line_spacing = 4.0;

    // --- Line 1: Session name (top, one line) ---
    let name_font = egui::FontId::proportional(SESSION_ROW_FONT_SIZE);
    let name_max_w = (rect.width() - 2.0 * pad).max(60.0);
    let name = entry.display_name();
    let name_job = egui::text::LayoutJob::simple(
        name.to_string(),
        name_font,
        text_color,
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
    let name_h = name_galley.size().y;
    let name_pos = egui::pos2(rect.min.x + pad, rect.min.y + 3.0);
    painter.galley(name_pos, name_galley, egui::Color32::WHITE);

    // --- Line 2: Token usage + date (bottom) ---
    let line2_y = name_pos.y + name_h + line_spacing;

    // Date label (right side, vertically centered on line 2)
    let date_str = entry.short_date();
    let date_font = egui::FontId::proportional(FONT_MICRO);
    let date_galley = ui.fonts(|f| f.layout_no_wrap(date_str, date_font, date_color));
    let date_w = date_galley.size().x;

    // Cost (left side of line 2)
    let cost_str = if entry.total_cost > 0.0 {
        format!("${:.2}", entry.total_cost)
    } else {
        String::new()
    };

    if !cost_str.is_empty() {
        let cost_font = egui::FontId::proportional(FONT_MICRO);
        let cost_galley = ui.fonts(|f| f.layout_no_wrap(cost_str, cost_font, tokens_color));
        let cost_pos = egui::pos2(rect.min.x + pad, line2_y);
        painter.galley(cost_pos, cost_galley, egui::Color32::WHITE);
    }

    // Date on the right side of line 2
    let date_pos = egui::pos2(
        rect.max.x - pad - date_w,
        line2_y,
    );
    painter.galley(date_pos, date_galley, egui::Color32::WHITE);
}

/// Draw [ ] brackets around a rect without full frame border.
fn draw_brackets(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(SESSION_ROW_BORDER_W_NORMAL, color);
    let w = 3.0; // bracket arm width
    let h = rect.height() * 0.7; // bracket height (70% of row)
    let y_top = rect.center().y - h / 2.0;
    let y_bot = rect.center().y + h / 2.0;
    let indent = 4.0; // horizontal indent from edge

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
}
