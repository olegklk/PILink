// PI Link — reusable retro hint bar.
//
// One widget, used by every mode (Dashboard, NewSession, SessionView,
// ModelSelector). Always pinned to the bottom edge, always full-width,
// always HINT_BAR_HEIGHT px tall.  The caller decides which buttons to
// show — the widget decides how they look.
//
// Layout contract
// ═══════════════════════════════════════════════════════════════════════
// A CentralPanel wraps the whole screen. Inside the panel:
//
//   1. Allocate content area, reserving HINT_BAR_RESERVED at the bottom:
//
//          let content_h = ui.available_height() - HINT_BAR_RESERVED;
//          ui.allocate_ui(vec2(w, content_h), |ui| { /* … main content … */ });
//
//   2. Render the bar (it consumes the remaining height automatically):
//
//          HintBar::show_from_slice(ui, &HINT_SELECT_BACK);

use eframe::egui;
use crate::theme::*;

// ── button descriptor ───────────────────────────────────────────────────

/// One button entry: key label (e.g. "A", "B", "↑↓", "X") + action text.
pub struct HintButton {
    /// Key name shown in brackets, e.g. `[A]`.
    pub key: &'static str,
    /// Human-readable label shown next to the key, e.g. `Select`.
    pub label: &'static str,
    /// Optional accent colour for the key brackets (defaults to `ACCENT`).
    pub key_color: Option<egui::Color32>,
}

impl HintButton {
    pub const fn new(key: &'static str, label: &'static str) -> Self {
        Self { key, label, key_color: None }
    }

    pub const fn with_color(mut self, color: egui::Color32) -> Self {
        self.key_color = Some(color);
        self
    }
}

/// Construct a `HintButton` from a `(key, label)` tuple.
impl From<(&'static str, &'static str)> for HintButton {
    fn from((key, label): (&'static str, &'static str)) -> Self {
        Self::new(key, label)
    }
}

// ── widget ──────────────────────────────────────────────────────────────

pub struct HintBar;

impl HintBar {
    /// Draw the retro hint bar. Call AFTER the main content area
    /// (which reserved HINT_BAR_RESERVED) has been laid out.
    pub fn show<B: AsRef<[HintButton]> + ?Sized>(ui: &mut egui::Ui, buttons: &B) {
        Self::show_inner(ui, buttons.as_ref());
    }

    pub fn show_from_slice(ui: &mut egui::Ui, buttons: &[HintButton]) {
        Self::show_inner(ui, buttons);
    }

    fn show_inner(ui: &mut egui::Ui, buttons: &[HintButton]) {
        if buttons.is_empty() {
            return;
        }

        let full_w = ui.available_width().max(0.0);

        egui::Frame::default()
            .fill(HINT_BAR_BG)
            .rounding(egui::Rounding::same(HINT_BAR_ROUNDING))
            .inner_margin(egui::Margin {
                left: HINT_BAR_PADDING_H,
                right: HINT_BAR_PADDING_H,
                top: HINT_BAR_PADDING_V,
                bottom: HINT_BAR_PADDING_V,
            })
            .stroke(egui::Stroke::new(HINT_BAR_BORDER_WIDTH, HINT_BAR_BORDER_COLOR))
            .show(ui, |ui| {
                ui.set_width(full_w);
                ui.set_height(HINT_BAR_HEIGHT - HINT_BAR_PADDING_V * 2.0);

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    for (i, btn) in buttons.iter().enumerate() {
                        // Gap between buttons (not before the first one)
                        if i > 0 {
                            ui.add_space(HINT_BAR_BUTTON_GAP);
                        }

                        // `[A]` — key brackets in accent colour
                        let key_color = btn.key_color.unwrap_or(ACCENT);
                        ui.label(
                            egui::RichText::new(format!("[{}]", btn.key))
                                .color(key_color)
                                .size(FONT_HINT)
                                .strong(),
                        );
                        ui.add_space(HINT_BAR_KEY_LABEL_GAP);

                        // label — white, retro font
                        ui.label(
                            egui::RichText::new(btn.label)
                                .color(WHITE)
                                .size(FONT_HINT),
                        );
                    }
                });
            });
    }
}

// ── built-in button sets (convenience) ──────────────────────────────────

/// Navigate / Select / Exit — used by Dashboard.
pub const HINT_NAVIGATE: [HintButton; 3] = [
    HintButton::new("↑↓", "Navigate"),
    HintButton::new("A", "Select"),
    HintButton::new("B", "Exit"),
];

/// Select / Back — used by ModelSelector, SessionView.
pub const HINT_SELECT_BACK: [HintButton; 2] = [
    HintButton::new("A", "Select"),
    HintButton::new("B", "Back"),
];

/// Scroll / Back — used by SessionView (paged).
/// Returns just the two real keys; callers can render a page label separately if desired.
pub fn hint_scroll_back(_current: usize, _total: usize) -> [HintButton; 2] {
    [
        HintButton::new("↕", "Scroll"),
        HintButton::new("B", "Back"),
    ]
}

/// Record / Send / Clear / Back — used by NewSession (voice).
pub const HINT_VOICE: [HintButton; 4] = [
    HintButton::new("A", "Record"),
    HintButton::new("X", "Send"),
    HintButton::new("Y", "Clear"),
    HintButton::new("B", "Back"),
];

/// Send / Clear / Back — used by NewSession (text fallback).
pub const HINT_TEXT: [HintButton; 3] = [
    HintButton::new("X", "Send"),
    HintButton::new("Y", "Clear"),
    HintButton::new("B", "Back"),
];
