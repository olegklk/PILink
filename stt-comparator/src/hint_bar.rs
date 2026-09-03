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

use crate::platform::{self, Platform};
use crate::theme::*;
use eframe::egui;

// ── platform-specific key labels ────────────────────────────────────────
//
// The same logical action is bound to different physical keys depending on
// the platform.  These helpers return the label string shown in the hint
// bar's `[key]` brackets.
//
//   Mac       : Enter (select), Esc (back), Q (page up), Z (page down)
//   Anbernic  : A    (select), B   (back), L2/R2 (page up), L1/R1 (page down)
//               both shoulder pairs work on both sides (lefty/righty);
//               in SessionView the d-pad ←/→ also page (see app.rs)
//
// The underlying egui key events are platform-agnostic (Enter / Escape /
// PageUp / PageDown); the device's gptokeyb daemon maps the gamepad buttons
// to those key codes.  See `anbernic_setup.md` §9.4.

fn key_select() -> &'static str {
    match platform::current() {
        Platform::Mac => "Enter",
        Platform::Anbernic => "A",
    }
}

fn key_back() -> &'static str {
    match platform::current() {
        Platform::Mac => "Esc",
        Platform::Anbernic => "B",
    }
}

fn key_page_up() -> &'static str {
    match platform::current() {
        Platform::Mac => "Q",
        Platform::Anbernic => "L2/R2",
    }
}

fn key_page_down() -> &'static str {
    match platform::current() {
        Platform::Mac => "Z",
        Platform::Anbernic => "L1/R1",
    }
}

fn key_clear() -> &'static str {
    match platform::current() {
        Platform::Mac => "Y",
        Platform::Anbernic => "Y",
    }
}

fn key_submit() -> &'static str {
    match platform::current() {
        Platform::Mac => "X",
        Platform::Anbernic => "X",
    }
}

fn key_edit() -> &'static str {
    // Tab on both platforms (Anbernic maps a button to Tab).
    "Tab"
}

fn key_menu() -> &'static str {
    // Mac: Tab opens the input actions menu (Clear / Send).
    // Anbernic: Y opens it (Y is a gamepad button, no typing conflict).
    match platform::current() {
        Platform::Mac => "Tab",
        Platform::Anbernic => "Y",
    }
}

fn key_tab() -> &'static str {
    "Tab"
}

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
        Self {
            key,
            label,
            key_color: None,
        }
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
        let origin = ui.cursor().min;

        // ── 2px accent separator line ─────────────────────────────────
        // Drawn at the very top of the reserved area.  The 2px stroke is
        // centred on (origin.y + 1), covering origin.y … origin.y + 2.
        // HINT_BAR_GAP (4px) total is advanced below, leaving a 2px visual
        // gap between the line bottom and the bar frame top.
        let line_y = origin.y + 1.0;
        ui.painter().hline(
            origin.x..=(origin.x + full_w),
            line_y,
            egui::Stroke::new(2.0, ACCENT),
        );

        // Advance past the gap area (line occupies first 2px of this space)
        ui.add_space(HINT_BAR_GAP);

        egui::Frame::default()
            .fill(HINT_BAR_BG)
            .rounding(egui::Rounding::same(HINT_BAR_ROUNDING))
            .inner_margin(egui::Margin {
                left: HINT_BAR_PADDING_H,
                right: HINT_BAR_PADDING_H,
                top: HINT_BAR_PADDING_V,
                bottom: HINT_BAR_PADDING_V,
            })
            .stroke(egui::Stroke::new(
                HINT_BAR_BORDER_WIDTH,
                HINT_BAR_BORDER_COLOR,
            ))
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
                        let key_size = FONTS.hint_bar.key_size();
                        ui.label(
                            egui::RichText::new(format!("[{}]", btn.key))
                                .color(key_color)
                                .size(key_size)
                                .strong(),
                        );
                        ui.add_space(HINT_BAR_KEY_LABEL_GAP);

                        // label — white, retro font
                        ui.label(
                            egui::RichText::new(btn.label)
                                .color(WHITE)
                                .size(FONTS.hint_bar.label_size()),
                        );
                    }
                });
            });
    }
}

// ── built-in button sets (convenience) ──────────────────────────────────
//
// Each set is a *function* (not a `const`) because the key labels depend on
// the active platform (see `key_*` helpers above).  Callers pass the result
// to `HintBar::show_from_slice(ui, &hint_…())`.
//
// Every scrollable screen also advertises pageUp / pageDown.

/// Dashboard hint bar.
///   Mac      : [Tab] Switch [Enter] Select [Esc] Exit  (unchanged)
///   Anbernic : [A] Open   [Y] Tab      [B] Back   (←/→ also cycle focus)
pub fn hint_navigate() -> Vec<HintButton> {
    match platform::current() {
        Platform::Anbernic => vec![
            HintButton::new("A", "Open"),
            HintButton::new("Y", "Tab"),
            HintButton::new("B", "Back"),
        ],
        Platform::Mac => vec![
            HintButton::new(key_select(), "Open"),
            HintButton::new(key_tab(), "Tab"),
            HintButton::new(key_back(), "Back"),
        ],
    }
}

/// Select / Back — used by SessionsView.
pub fn hint_sessions() -> Vec<HintButton> {
    vec![
        HintButton::new(key_select(), "Open"),
        HintButton::new(key_back(), "Back"),
    ]
}

/// Select / Back / pageUp / pageDown — used by ModelSelector.
pub fn hint_select_back() -> Vec<HintButton> {
    vec![
        HintButton::new(key_select(), "Select"),
        HintButton::new(key_back(), "Back"),
        HintButton::new(key_page_up(), "pgUp"),
        HintButton::new(key_page_down(), "pgDown"),
    ]
}

/// Back / pageUp / pageDown — used by SessionView (paged).
/// Callers can render a page label separately if desired.
pub fn hint_scroll_back() -> Vec<HintButton> {
    vec![
        HintButton::new(key_back(), "Back"),
        HintButton::new(key_page_up(), "pgUp"),
        HintButton::new(key_page_down(), "pgDown"),
    ]
}

/// SessionView hint bar (with text/prompt input).
///   Mac      : [A] Text  [Tab] Model [Esc] Back [Q] pgUp [Z] pgDn  (unchanged)
///   Anbernic : [A] Prompt [Y] Tab    [←] PgUp   [→] PgDn [B] Back
///              (shoulders L2/R2 = pgUp, L1/R1 = pgDn also work)
pub fn hint_session_text() -> Vec<HintButton> {
    match platform::current() {
        Platform::Anbernic => vec![
            HintButton::new("A", "Prompt"),
            HintButton::new("Y", "Tab"),
            HintButton::new("←", "PgUp"),
            HintButton::new("→", "PgDn"),
            HintButton::new("B", "Back"),
        ],
        Platform::Mac => vec![
            HintButton::new("A", "Prompt"),
            HintButton::new("Tab", "Tab"),
            HintButton::new(key_back(), "Back"),
            HintButton::new(key_page_up(), "pgUp"),
            HintButton::new(key_page_down(), "pgDn"),
        ],
    }
}

/// Rec. / Menu / Back / pageUp / pageDown — used by NewSession (voice).
/// Direct Send (X) and Clear (Y) are replaced by a single Menu entry
/// (Tab on Mac, Y on Anbernic) that opens a Clear / Send context menu.
pub fn hint_voice() -> Vec<HintButton> {
    vec![
        HintButton::new(key_select(), "Rec."),
        HintButton::new(key_menu(), "Menu"),
        HintButton::new(key_back(), "Back"),
        HintButton::new(key_page_up(), "pgUp"),
        HintButton::new(key_page_down(), "pgDn"),
    ]
}

/// Menu / Back / pageUp / pageDown — used by NewSession (text fallback) and
/// TextInput follow-up on Mac. Send (X) and Clear (Y) are no longer bound
/// directly — they live behind the Menu (Tab on Mac, Y on Anbernic).
pub fn hint_text() -> Vec<HintButton> {
    vec![
        HintButton::new(key_menu(), "Menu"),
        HintButton::new(key_back(), "Back"),
        HintButton::new(key_page_up(), "pgUp"),
        HintButton::new(key_page_down(), "pgDown"),
    ]
}

/// Menu / Back — Mac text-input only. No pgUp/pgDown because on Mac those
/// keys (Q/Z) are captured as literal text characters by the TextEdit widget.
pub fn hint_text_mac() -> Vec<HintButton> {
    vec![
        HintButton::new(key_menu(), "Menu"),
        HintButton::new(key_back(), "Back"),
    ]
}

/// ProjectSelector hint bar.
///   Mac      : [Enter] Select [Y] Manage [Tab] Settings [Esc] Exit  (unchanged)
///   Anbernic : [A] Start   [X] Settings [Y] Manage    [B] Exit
pub fn hint_project() -> Vec<HintButton> {
    match platform::current() {
        Platform::Anbernic => vec![
            HintButton::new("A", "Open"),
            HintButton::new("X", "Settings"),
            HintButton::new("Y", "Manage"),
            HintButton::new("B", "Exit"),
        ],
        Platform::Mac => vec![
            HintButton::new(key_select(), "Open"),
            HintButton::new(key_tab(), "Settings"),
            HintButton::new(key_clear(), "Manage"),
            HintButton::new(key_back(), "Exit"),
        ],
    }
}

/// Select char / Backspace / Menu / Back — used by On-screen keyboard.
/// (Legacy combined hint — prefer hint_keyboard_normal / hint_keyboard_edit.)
pub fn hint_keyboard() -> Vec<HintButton> {
    vec![
        HintButton::new(key_select(), "Char"),
        HintButton::new(key_clear(), "Del"),
        HintButton::new(key_submit(), "Menu"),
        HintButton::new(key_back(), "Back"),
    ]
}

/// On-screen keyboard — edit mode (cursor in the input field).
///   Mac      : [Tab] Done [↑↓←→] Move [Y] Del [Enter] Char [X] Menu  (unchanged)
///   Anbernic : [A] Char  [Y] Del      [X] Menu [R1] Done  [B] Back
pub fn hint_keyboard_edit() -> Vec<HintButton> {
    match platform::current() {
        Platform::Anbernic => vec![
            HintButton::new("A", "Char"),
            HintButton::new("Y", "Del"),
            HintButton::new("X", "Menu"),
            HintButton::new("R1", "Done"),
            HintButton::new("B", "Back"),
        ],
        Platform::Mac => vec![
            HintButton::new(key_edit(), "Done"),
            HintButton::new(key_clear(), "Del"),
            HintButton::new(key_select(), "Char"),
            HintButton::new(key_submit(), "Menu"),
        ],
    }
}

/// On-screen keyboard — normal mode (cursor on the keyboard grid).
///   Mac      : [Tab] Edit [Enter] Char [Y] Del [X] Menu [Esc] Back  (unchanged)
///   Anbernic : [A] Char  [Y] Del      [X] Menu [R1] Edit [B] Back
pub fn hint_keyboard_normal() -> Vec<HintButton> {
    match platform::current() {
        Platform::Anbernic => vec![
            HintButton::new("A", "Char"),
            HintButton::new("Y", "Del"),
            HintButton::new("X", "Menu"),
            HintButton::new("R1", "Edit"),
            HintButton::new("B", "Back"),
        ],
        Platform::Mac => vec![
            HintButton::new(key_edit(), "Edit"),
            HintButton::new(key_select(), "Char"),
            HintButton::new(key_clear(), "Del"),
            HintButton::new(key_submit(), "Menu"),
            HintButton::new(key_back(), "Back"),
        ],
    }
}

// ── layout-width tests ──────────────────────────────────────────────────
//
// The Anbernic screen is 640px wide. Paired shoulder labels ("L2/R2",
// "L1/R1") are the widest page-hint labels so far — guard every built-in
// button set against overflowing the 640px bar (regression test for the
// global L1/L2/R1/R2 remap).
#[cfg(test)]
mod width_tests {
    use super::*;
    use eframe::egui::FontSelection;

    const SCREEN_W: f32 = 640.0;

    /// Register only the fonts the hint bar uses (UiFont), mirroring main.rs.
    fn ctx_with_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let ui_bytes = include_bytes!("../assets/fonts/F77MinecraftRegular-0VYv.ttf");
        fonts.font_data.insert(
            "UiFont".into(),
            egui::FontData::from_static(ui_bytes).into(),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "UiFont".into());
        fonts
            .families
            .entry(egui::FontFamily::Name("UiFont".into()))
            .or_default()
            .push("UiFont".into());
        ctx.set_fonts(fonts);
        ctx
    }

    fn text_width(ctx: &egui::Context, s: &str, px: f32) -> f32 {
        ctx.fonts(|f| {
            let job = egui::text::LayoutJob::simple(
                s.to_owned(),
                egui::FontId::new(px, egui::FontFamily::Name("UiFont".into())),
                egui::Color32::WHITE,
                f32::INFINITY, // no wrap
            );
            f.layout_job(job).size().x
        })
    }

    /// Total intrinsic width of one hint-bar row (same arithmetic as
    /// `show_inner`: per button [key] + gap + label, button gaps, side padding).
    fn row_width(ctx: &egui::Context, buttons: &[HintButton]) -> f32 {
        let key_px = FONTS.hint_bar.key_size();
        let label_px = FONTS.hint_bar.label_size();
        let mut w = 2.0 * HINT_BAR_PADDING_H;
        for (i, b) in buttons.iter().enumerate() {
            if i > 0 {
                w += HINT_BAR_BUTTON_GAP;
            }
            w += text_width(ctx, &format!("[{}]", b.key), key_px);
            w += HINT_BAR_KEY_LABEL_GAP;
            w += text_width(ctx, b.label, label_px);
        }
        w
    }

    #[test]
    fn anbernic_bars_fit_640px() {
        std::env::set_var("PI_LINK_PLATFORM", "anbernic");
        let ctx = ctx_with_fonts();
        // Fonts initialize on the first run pass — do a no-op frame.
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let sets: Vec<(&str, Vec<HintButton>)> = vec![
            ("hint_navigate", hint_navigate()),
            ("hint_sessions", hint_sessions()),
            ("hint_select_back", hint_select_back()),
            ("hint_scroll_back", hint_scroll_back()),
            ("hint_session_text", hint_session_text()),
            ("hint_voice", hint_voice()),
            ("hint_text", hint_text()),
            ("hint_project", hint_project()),
            ("hint_keyboard", hint_keyboard()),
            ("hint_keyboard_edit", hint_keyboard_edit()),
            ("hint_keyboard_normal", hint_keyboard_normal()),
        ];
        let mut failures = Vec::new();
        for (name, buttons) in &sets {
            let w = row_width(&ctx, buttons);
            println!("{name}: {w:.0}px / {SCREEN_WIDTH_LIMIT}", SCREEN_WIDTH_LIMIT = SCREEN_W);
            if w > SCREEN_W {
                failures.push(format!("{name}: {w:.0}px > {SCREEN_W}px"));
            }
        }
        assert!(
            failures.is_empty(),
            "hint bar rows overflow 640px: {failures:?}"
        );
    }

    #[test]
    fn mac_bars_fit_640px() {
        std::env::set_var("PI_LINK_PLATFORM", "mac");
        let ctx = ctx_with_fonts();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let sets: Vec<(&str, Vec<HintButton>)> = vec![
            ("hint_navigate", hint_navigate()),
            ("hint_select_back", hint_select_back()),
            ("hint_session_text", hint_session_text()),
            ("hint_voice", hint_voice()),
            ("hint_text", hint_text()),
            ("hint_project", hint_project()),
            ("hint_keyboard_edit", hint_keyboard_edit()),
            ("hint_keyboard_normal", hint_keyboard_normal()),
        ];
        let mut failures = Vec::new();
        for (name, buttons) in &sets {
            let w = row_width(&ctx, buttons);
            println!("{name}: {w:.0}px / {SCREEN_W}");
            if w > SCREEN_W {
                failures.push(format!("{name}: {w:.0}px > {SCREEN_W}px"));
            }
        }
        assert!(
            failures.is_empty(),
            "hint bar rows overflow 640px: {failures:?}"
        );
    }
}
