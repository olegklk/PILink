// PI Link — visual theme constants (colors, fonts, styles).
//
// Centralised so that every mode (Dashboard, NewSession, SessionView, etc.)
// agrees on the palette.

use egui::{Color32, Rounding, Stroke};

// ── screen ──────────────────────────────────────────────────────────────
pub const SCREEN_W: f32 = 640.0;
pub const SCREEN_H: f32 = 480.0;

// ── palette ─────────────────────────────────────────────────────────────
pub const BG: Color32           = Color32::from_rgb(18, 20, 28);
pub const PANEL_BG: Color32     = Color32::from_rgb(28, 32, 44);
pub const SECTION_BG: Color32   = Color32::from_rgb(35, 40, 55);
pub const SECTION_FOCUS_BG: Color32 = Color32::from_rgb(50, 55, 75);

// ── accent colours ──────────────────────────────────────────────────────
pub const ACCENT: Color32       = Color32::from_rgb(96, 165, 250);
pub const ACCENT_RED: Color32   = Color32::from_rgb(239, 68, 68);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
pub const ACCENT_YELLOW: Color32 = Color32::from_rgb(251, 191, 36);
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(168, 85, 247);

pub const WHITE: Color32         = Color32::WHITE;
pub const MUTED: Color32         = Color32::from_rgb(148, 163, 184);
pub const DIM: Color32           = Color32::from_rgb(100, 110, 130);

// ── session status colours ──────────────────────────────────────────────
pub const STATUS_WORKING: Color32  = Color32::from_rgb(59, 130, 246);   // blue
pub const STATUS_WAITING: Color32  = Color32::from_rgb(168, 85, 247);   // purple
pub const STATUS_DONE: Color32     = Color32::from_rgb(34, 197, 94);    // green

// ── font sizes ──────────────────────────────────────────────────────────
pub const FONT_TITLE: f32     = 24.0;
pub const FONT_BODY: f32      = 18.0;
pub const FONT_SMALL: f32     = 13.0;
pub const FONT_MICRO: f32     = 11.0;
pub const FONT_HINT: f32      = 24.0;   // 3x FONT_MICRO for bottom hint bars
pub const FONT_HUGE: f32      = 48.0;
pub const FONT_TEXT_INPUT: f32 = 30.0;

// ── helpers: rounded frames ─────────────────────────────────────────────
pub fn frame_panel() -> egui::Frame {
    egui::Frame::default()
        .fill(PANEL_BG)
        .stroke(Stroke::new(1.0, ACCENT))
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::same(10.0))
}

pub fn frame_section(focused: bool) -> egui::Frame {
    let bg = if focused { SECTION_FOCUS_BG } else { SECTION_BG };
    let stroke_col = if focused { ACCENT_YELLOW } else { ACCENT };
    let stroke_w = if focused { 2.0 } else { 1.0 };
    egui::Frame::default()
        .fill(bg)
        .stroke(Stroke::new(stroke_w, stroke_col))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(8.0))
}

pub fn frame_fullscreen() -> egui::Frame {
    egui::Frame::default()
        .fill(BG)
        .stroke(Stroke::new(2.0, ACCENT))
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(12.0))
}
