// PI Link — Provider Selector component.
//
// First step of the two-step model selection flow:
//   1. ProviderSelector — pick a provider (anthropic, openai, google, …)
//   2. ModelSelector    — pick a model from that provider (no provider prefix)
//
// Displays a scrollable list of unique provider names with cursor navigation:
//   ↑/↓ — move cursor (wrap-around)
//   A   — select the cursor's provider → go to ModelSelector
//   B   — cancel (back without changing)
//
// Built on top of the generic [CursorList](crate::cursor_list::CursorList) component.

use eframe::egui;
use std::collections::BTreeSet;

use crate::cursor_list::CursorList;
use crate::session::Model;
use crate::theme::{ACCENT, ACCENT_YELLOW, FONTS, MODEL_SELECTOR_ROW_GAP, MUTED, WHITE};

// ── Prefix symbols ─────────────────────────────────────────────────────
const PREFIX_SELECTED_CURSOR: &str = "▶ ";
const PREFIX_SELECTED: &str = "★ ";
const PREFIX_CURSOR: &str = "→ ";
const PREFIX_EMPTY: &str = "  ";

// ── Actions ─────────────────────────────────────────────────────────────

pub enum ProviderSelectorAction {
    None,
    Select,
    Cancel,
}

// ── Component ───────────────────────────────────────────────────────────

pub struct ProviderSelector {
    list: CursorList,
    /// Index of the currently active provider (the one matching the current model).
    selected_idx: usize,
}

impl ProviderSelector {
    pub fn new() -> Self {
        Self {
            list: CursorList::new(),
            selected_idx: 0,
        }
    }

    /// Extract unique provider names from the model list (sorted, stable order).
    pub fn extract_providers(models: &[Model]) -> Vec<String> {
        let mut seen = BTreeSet::new();
        for m in models {
            seen.insert(m.provider.clone());
        }
        seen.into_iter().collect()
    }

    /// Call when entering the selector to sync cursor with the currently active provider.
    pub fn sync_with_current(&mut self, providers: &[String], current: Option<&Model>) {
        self.selected_idx = match current {
            Some(cm) => providers
                .iter()
                .position(|p| p == &cm.provider)
                .unwrap_or(0),
            None => 0,
        };
        self.list
            .sync_with_selected(self.selected_idx, providers.len());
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

    /// Return the provider name currently under the cursor.
    pub fn cursor_provider<'a>(&self, providers: &'a [String]) -> Option<&'a str> {
        providers.get(self.list.cursor()).map(|s| s.as_str())
    }

    /// Render the full provider selector into the given UI area.
    ///
    /// `viewport_h` — available height for the list (already excluding HintBar).
    /// Returns action taken this frame.
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        providers: &[String],
        viewport_h: f32,
    ) -> ProviderSelectorAction {
        if providers.is_empty() {
            ui.label(
                egui::RichText::new("(no providers available)")
                    .color(MUTED)
                    .size(FONTS.ui.main_size()),
            );
            return ProviderSelectorAction::None;
        }

        let selected = self.selected_idx;

        self.list.draw(
            ui,
            providers,
            viewport_h,
            MODEL_SELECTOR_ROW_GAP,
            |ui, i, provider, is_cursor| {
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
                        egui::RichText::new(provider)
                            .color(col)
                            .size(FONTS.ui.selector_size())
                            .strong(),
                    );
                });
            },
        );

        ProviderSelectorAction::None
    }
}
