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
//   - selected (current active model): yellow text
//   - cursor (navigating target): cyan text
//   - selected + cursor: cyan text (cursor wins — cyan = "I'm navigating here")
//   - normal: white text

use eframe::egui;

use crate::cursor_list::CursorList;
use crate::session::Model;
use crate::theme::{ACCENT, ACCENT_YELLOW, FONTS, MODEL_SELECTOR_ROW_GAP, MUTED, WHITE};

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

    /// Move cursor up by one page (visible rows) with wrap-around.
    pub fn page_up(&mut self, n: usize) {
        self.list.page_up(n);
    }

    /// Move cursor down by one page (visible rows) with wrap-around.
    pub fn page_down(&mut self, n: usize) {
        self.list.page_down(n);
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
                    .size(FONTS.ui.main_size()),
            );
            return ModelSelectorAction::None;
        }

        let selected = self.selected_idx;

        self.list.draw(
            ui,
            models,
            viewport_h,
            MODEL_SELECTOR_ROW_GAP,
            |ui, i, model, is_cursor| {
                let is_selected = i == selected;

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

                // Show only model name — provider is shown on the previous
                // ProviderSelector screen, so repeating it here is redundant.
                let text = model.model.clone();

                // Colors:
                //   cursor: cyan (ACCENT) — primary focus indicator
                //   selected only: yellow
                //   normal: white
                let col = if is_cursor {
                    ACCENT
                } else if is_selected {
                    ACCENT_YELLOW
                } else {
                    WHITE
                };

                // Prefix glyph renders at the reduced glyph scale so ★/→/▶
                // stay proportional to the model text.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if !prefix.trim().is_empty() {
                        ui.label(
                            egui::RichText::new(prefix)
                                .color(col)
                                .size(FONTS.ui.selector_size())
                                .strong(),
                        );
                    }
                    ui.label(
                        egui::RichText::new(&text)
                            .color(col)
                            .size(FONTS.ui.selector_size())
                            .strong(),
                    );
                });
            },
        );

        ModelSelectorAction::None
    }
}
