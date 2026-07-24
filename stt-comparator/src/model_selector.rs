// PI Link — Model Selector component.
//
// Displays a scrollable list of models with cursor navigation:
//   ↑/↓ — move cursor (wrap-around)
//   A   — select the cursor's model
//   B   — cancel (back without changing)
//
// Built on top of the generic [CursorList](crate::cursor_list::CursorList) component.
//
// Visual states:
//   - selected (current active model): yellow text, no background
//   - cursor (navigating target): white text + accent background
//   - selected + cursor: yellow text (primary focus indicator)
//   - normal: plain white text

use eframe::egui;

use crate::cursor_list::CursorList;
use crate::session::Model;
use crate::theme::*;

// ── Prefix symbols ─────────────────────────────────────────────────────
const PREFIX_SELECTED_CURSOR: &str = "▶ ";
const PREFIX_SELECTED: &str        = "★ ";
const PREFIX_CURSOR: &str          = "→ ";
const PREFIX_EMPTY: &str           = "  ";

// ─ Actions ─────────────────────────────────────────────────────────────

pub enum ModelSelectorAction {
    None,
    Select,
    Cancel,
}

// ── Component ───────────────────────────────────────────────────────────

pub struct ModelSelector {
    list: CursorList,
    selected_idx: usize,
}

impl ModelSelector {
    pub fn new() -> Self {
        Self {
            list: CursorList::new(),
            selected_idx: 0,
        }
    }

    /// Call when entering the selector to sync cursor with the currently active model.
    pub fn sync_with_current(&mut self, models: &[Model], current: Option<&Model>) {
        self.selected_idx = match current {
            Some(cm) => models.iter().position(|m| m == cm).unwrap_or(0),
            None => 0,
        };
        self.list.sync_with_selected(self.selected_idx, models.len());
    }

    /// Move cursor up with wrap-around.
    pub fn focus_up(&mut self, n: usize) {
        self.list.focus_up(n);
    }

    /// Move cursor down with wrap-around.
    pub fn focus_down(&mut self, n: usize) {
        self.list.focus_down(n);
    }

    /// Return the model currently under the cursor.
    pub fn cursor_model<'a>(&self, models: &'a [Model]) -> Option<&'a Model> {
        models.get(self.list.cursor())
    }

    /// Render the full model selector into the given UI area.
    ///
    /// `viewport_h` — available height for the list (already excluding HintBar).
    /// Returns action taken this frame.
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        models: &[Model],
        viewport_h: f32,
    ) -> ModelSelectorAction {
        if models.is_empty() {
            ui.label(
                egui::RichText::new("(no models available)")
                    .color(MUTED)
                    .size(FONT_BODY),
            );
            return ModelSelectorAction::None;
        }

        let selected = self.selected_idx;
        let _cursor = self.list.cursor();

        self.list.draw(
            ui,
            models,
            viewport_h,
            MODEL_SELECTOR_ROW_H,
            MODEL_SELECTOR_ROW_GAP,
            |ui, models, cursor, _n| {
                for (i, model) in models.iter().enumerate() {
                    let is_selected = i == selected;
                    let is_cursor = i == cursor;

                    // Prefix: ★ (selected), → (cursor), ▶ (both), empty (none)
                    let prefix = if is_selected && is_cursor {
                        PREFIX_SELECTED_CURSOR
                    } else if is_selected {
                        PREFIX_SELECTED
                    } else if is_cursor {
                        PREFIX_CURSOR
                    } else {
                        PREFIX_EMPTY
                    };

                    let text = format!("{}{}/{}", prefix, model.provider, model.model);

                    // Colors:
                    //   selected (current model): yellow — always "in focus"
                    //   cursor target: white + accent background
                    //   normal: white
                    let (col, bg) = if is_selected {
                        (ACCENT_YELLOW, None)
                    } else if is_cursor {
                        (WHITE, Some(SECTION_FOCUS_BG))
                    } else {
                        (WHITE, None)
                    };

                    if let Some(bg_col) = bg {
                        egui::Frame::default()
                            .fill(bg_col)
                            .rounding(egui::Rounding::same(MODEL_SELECTOR_HIGHLIGHT_ROUNDING))
                            .inner_margin(egui::Margin {
                                left:  MODEL_SELECTOR_HIGHLIGHT_PADDING_H,
                                right: MODEL_SELECTOR_HIGHLIGHT_PADDING_H,
                                top:   MODEL_SELECTOR_HIGHLIGHT_PADDING_V,
                                bottom:MODEL_SELECTOR_HIGHLIGHT_PADDING_V,
                            })
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&text)
                                        .color(col)
                                        .size(FONT_BODY)
                                        .strong(),
                                );
                            });
                    } else {
                        ui.label(
                            egui::RichText::new(&text)
                                .color(col)
                                .size(FONT_BODY)
                                .strong(),
                        );
                    }
                }
            },
        );

        ModelSelectorAction::None
    }
}
