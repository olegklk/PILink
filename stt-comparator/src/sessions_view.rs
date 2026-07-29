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
use crate::hint_bar;
use crate::hint_bar::HintBar;
use crate::screen_header::ScreenHeader;
use crate::session::{PiRpcClient, SessionEntry};
use crate::theme::*;

pub struct SessionsView;

impl SessionsView {
    /// Draw the full-screen sessions list.
    /// Returns the index of the session the user opened (A key), if any.
    pub fn draw(
        list: &mut CursorList,
        ctx: &egui::Context,
        rpc: &PiRpcClient,
    ) -> Option<usize> {
        let history = rpc.session_history();
        let count = history.len();

        let mut open_idx: Option<usize> = None;

        // Detect A key (Enter/Space)
        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key { key, pressed: true, repeat: false, .. } = ev {
                    match key {
                        egui::Key::Enter | egui::Key::Space => {
                            if count > 0 {
                                open_idx = Some(list.cursor());
                            }
                        }
                        _ => {}
                    }
                }
            }
        });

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

                ui.add_space(SECTION_SPACING_Y);
                HintBar::show_from_slice(ui, &hint_bar::hint_sessions());
            });

        open_idx
    }
}

/// Render a single session row with complex content:
///   - Left: preview text (first user message snippet)
///   - Right: timestamp
///
/// Uses [ ] brackets for focus styling (no full frame border):
///   - Not focused: dim brackets
///   - Focused: yellow brackets, cyan text
fn render_session_row(ui: &mut egui::Ui, entry: &SessionEntry, is_cursor: bool) {
    let text_color = if is_cursor { ACCENT } else { WHITE };
    let date_color = if is_cursor { ACCENT } else { DIM };
    let bracket_color = if is_cursor { ACCENT_YELLOW } else { DIM };

    // Allocate row area
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), SESSION_ROW_HEIGHT),
        egui::Sense::hover(),
    );

    let painter = ui.painter();

    // Draw [ ] brackets
    draw_brackets(painter, rect, bracket_color);

    // Text layout inside brackets
    let inner_rect = rect.shrink(SESSION_ROW_PADDING + 18.0); // 18 for bracket width approximation
    let preview = truncate_str(entry.display_name(), 30);

    // Use vertical layout for two-line content
    // But simpler: horizontal with date on right
    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(inner_rect),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&preview)
                        .color(text_color)
                        .size(SESSION_ROW_FONT_SIZE)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(entry.short_date())
                            .color(date_color)
                            .size(FONT_MICRO),
                    );
                });
            });
        },
    );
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

fn truncate_str(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", s)
    }
}
