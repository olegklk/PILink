// PI Link — reusable ScreenHeader component.
//
// Every top-level screen (Dashboard, ModelSelector, SessionView, NewSession)
// renders this header as the first child of its CentralPanel so the user
// always sees the connection status in the same position.
//
// Layout (left → right):
//   [title]                                [trailing] [dot]
//
// The connection dot is right-aligned so it's instantly recognisable
// regardless of which screen you're on.

use eframe::egui;
use egui::Color32;

use crate::session::{ModelAvailability, PiRpcClient};
use crate::theme::*;

// ── constants ──────────────────────────────────────────────────────────

/// Gap between adjacent header elements.
const HEADER_GAP: f32 = 6.0;

// ── ConnectionDot ───────────────────────────────────────────────────────

/// Tiny coloured indicator showing the RPC connection state.
///
/// Used inside [ScreenHeader] but also available standalone when a screen
/// wants to render the dot in a non-standard position.
pub struct ConnectionDot;

impl ConnectionDot {
    /// Draw the connection dot into the current UI row.
    pub fn show(ui: &mut egui::Ui, rpc: &PiRpcClient) {
        let (col, glyph) = match rpc.state() {
            crate::session::RpcState::Connected    => (STATUS_DONE,   "●"),
            crate::session::RpcState::Connecting   => (ACCENT_YELLOW, "◌"),
            crate::session::RpcState::Error(_)     => (Color32::from_rgb(220, 50, 50), "✗"),
            crate::session::RpcState::Disconnected => (MUTED,        "○"),
        };
        ui.label(
            egui::RichText::new(glyph)
                .color(col)
                .size(FONT_SMALL),
        );
    }

    /// Like `show`, but takes a [ModelAvailability] value (for screens that
    /// want to convey "connecting to PI / PI unreachable").
    pub fn show_from_availability(ui: &mut egui::Ui, av: &ModelAvailability<'_>) {
        let (col, glyph) = match av {
            ModelAvailability::ConnectingRelay { .. }
            | ModelAvailability::StartingPi { .. }       => (ACCENT_YELLOW, "◌"),
            ModelAvailability::RelayUnavailable { .. }   => (Color32::from_rgb(220, 50, 50), "✗"),
            ModelAvailability::Available(models) if models.is_empty() => (MUTED, "○"),
            ModelAvailability::Available(_)              => (STATUS_DONE,   "●"),
        };
        ui.label(
            egui::RichText::new(glyph)
                .color(col)
                .size(FONT_SMALL),
        );
    }
}

// ── ScreenHeader ────────────────────────────────────────────────────────

/// One-row header rendered at the top of every top-level screen.
///
/// Use inside `CentralPanel` before the main content:
///
/// ```rust,ignore
/// egui::CentralPanel::default().show(ctx, |ui| {
///     ScreenHeader::new("Model")
///         .trailing_text("15k/200k 0.01$", WHITE)
///         .draw(ui, rpc);
///     // main content...
/// });
/// ```
pub struct ScreenHeader {
    pub title: String,
    pub title_color: Color32,
    /// Optional element rendered immediately before the connection dot.
    pub trailing: Option<String>,
    pub trailing_color: Color32,
}

impl ScreenHeader {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            title_color: WHITE,
            trailing: None,
            trailing_color: WHITE,
        }
    }

    pub fn title_color(mut self, color: Color32) -> Self {
        self.title_color = color;
        self
    }

    pub fn trailing_text(mut self, text: impl Into<String>, color: Color32) -> Self {
        self.trailing = Some(text.into());
        self.trailing_color = color;
        self
    }

    /// Render the header row: title (left), trailing + dot (right).
    pub fn draw(&self, ui: &mut egui::Ui, rpc: &PiRpcClient) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = HEADER_GAP;

            // 1. Title — left-aligned, takes remaining space
            ui.label(
                egui::RichText::new(&self.title)
                    .color(self.title_color)
                    .size(FONT_TITLE)
                    .strong(),
            );

            // 2. Right-aligned trailing + dot
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = HEADER_GAP;
                ConnectionDot::show(ui, rpc);
                if let Some(ref text) = self.trailing {
                    ui.label(
                        egui::RichText::new(text)
                            .color(self.trailing_color)
                            .size(FONT_TITLE)
                            .strong(),
                    );
                }
            });
        });
    }

    /// Render a header whose right side conveys model-handshake status
    /// instead of the generic connection dot. Used by [ModelSelector] to
    /// show "◌ Connecting relay…", "◌ Starting PI…", "✗ PI Unreachable",
    /// or "● 12 models" instead of the generic RPC connection dot.
    pub fn draw_with_availability(&self, ui: &mut egui::Ui, av: &ModelAvailability<'_>) {
        let (av_text, av_color) = match av {
            ModelAvailability::ConnectingRelay { .. } => {
                ("Connecting relay…".into(), ACCENT_YELLOW)
            }
            ModelAvailability::StartingPi { .. } => {
                ("Starting PI…".into(), ACCENT_YELLOW)
            }
            ModelAvailability::RelayUnavailable { .. } => {
                ("PI Unreachable".into(), Color32::from_rgb(220, 50, 50))
            }
            ModelAvailability::Available(models) if models.is_empty() => {
                ("0 models".into(), MUTED)
            }
            ModelAvailability::Available(models) => {
                (format!("{} models", models.len()), STATUS_DONE)
            }
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = HEADER_GAP;

            ui.label(
                egui::RichText::new(&self.title)
                    .color(self.title_color)
                    .size(FONT_TITLE)
                    .strong(),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = HEADER_GAP;
                ui.label(
                    egui::RichText::new(&av_text)
                        .color(av_color)
                        .size(FONT_SMALL)
                        .strong(),
                );
            });
        });
    }
}

// ── PulsingDot ──────────────────────────────────────────────────────────

/// Animated pulsing dot next to a status label (e.g. "● Working").
///
/// Replaces the duplicate pulse logic that previously lived in
/// dashboard.rs and session view. Use it whenever you show a "live"
/// status indicator that should attract the user's eye.
pub struct PulsingDot {
    pub color: Color32,
    pub label: &'static str,
    pub size: f32,
}

impl PulsingDot {
    pub fn new(color: Color32, label: &'static str) -> Self {
        Self { color, label, size: 6.0 }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn show(&self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(self.size, self.size),
            egui::Sense::hover(),
        );
        ui.painter().circle_filled(rect.center(), self.size / 2.0, self.color);

        let t = ctx.input(|i| i.time);
        let pulse = ((t * 3.0).sin() * 0.5 + 0.5) as f32;
        let pulse_col = egui::Color32::from_rgba_unmultiplied(
            self.color.r(), self.color.g(), self.color.b(),
            (pulse * STATUS_PULSE_ALPHA_MAX) as u8,
        );
        let (rect2, _) = ui.allocate_exact_size(
            egui::vec2(self.size, self.size),
            egui::Sense::hover(),
        );
        ui.painter().circle_filled(rect2.center(), self.size / 2.0 - 0.5, pulse_col);

        ui.label(
            egui::RichText::new(self.label)
                .color(self.color)
                .size(FONT_SMALL),
        );
    }
}
