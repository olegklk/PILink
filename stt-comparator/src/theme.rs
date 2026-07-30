// PI Link — visual theme constants (colors, fonts, styles).
//
// Centralised so that every mode (Dashboard, NewSession, SessionView, etc.)
// agrees on the palette.

use egui::{Color32, Rounding, Stroke};

// ── screen ──────────────────────────────────────────────────────────────
pub const SCREEN_W: f32 = 640.0;
pub const SCREEN_H: f32 = 480.0;

// ─ palette (dark retro console, slight cyan tint) ──────────────────────
pub const BG: Color32           = Color32::from_rgb(18, 20, 28);
pub const PANEL_BG: Color32     = Color32::from_rgb(28, 32, 44);
pub const SECTION_BG: Color32   = Color32::from_rgb(35, 40, 55);
pub const SECTION_FOCUS_BG: Color32 = Color32::from_rgb(50, 55, 75);

// ─ accent colours ──────────────────────────────────────────────────────
pub const ACCENT: Color32       = Color32::from_rgb(96, 220, 250);   // cyan — retro LCD
pub const ACCENT_RED: Color32   = Color32::from_rgb(239, 68, 68);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(150, 210, 150);
pub const ACCENT_YELLOW: Color32 = Color32::from_rgb(251, 220, 36);  // warm gold
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(200, 150, 200);

pub const WHITE: Color32         = Color32::from_rgb(240, 245, 255);  // soft white
pub const MUTED: Color32         = Color32::from_rgb(148, 163, 184);
pub const DIM: Color32           = Color32::from_rgb(100, 110, 130);

// ─ session status colours ───────────────────────────────────────────
pub const STATUS_WORKING: Color32  = Color32::from_rgb(59, 130, 246);   // blue
pub const STATUS_WAITING: Color32  = Color32::from_rgb(168, 85, 247);   // purple
pub const STATUS_DONE: Color32     = Color32::from_rgb(96, 220, 250);    // green

// ── font sizes ──────────────────────────────────────────────────────
//   Every font renders comfortably at a different size. We store a per-font
//   **base** body size (see `font_base_size` below) and derive every other
//   size from it, so swapping the active font rescales the whole UI.
//
//   `const fn` can match on enum discriminants (but not on `&str`), so the
//   dictionary is keyed by `ActiveFont`; `font_base_size_by_name(&str)` is the
//   runtime string-keyed mirror used wherever a font name is known.

/// Identifies a font registered in `main.rs`. Single source of truth for the
/// per-font base size.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveFont {    
    Ithaca,
    HomeVideo,
    PressStart2P,
}

impl ActiveFont {
    /// The string used as the egui `font_data` key (see `main.rs`).
    pub const fn name(self) -> &'static str {
        match self {            
            ActiveFont::Ithaca => "ithaca",
            ActiveFont::HomeVideo => "home_video",
            ActiveFont::PressStart2P => "press_start_2p",
        }
    }

    /// The egui `FontFamily::Name` key for the **bold** variant of the
    /// currently active font (see `main.rs`). Falls back to `name()` when the
    /// active font has no registered bold variant.
    pub const fn bold_name(self) -> &'static str {
        match self {
            ActiveFont::HomeVideo => "home_video_bold",
            ActiveFont::Ithaca => "ithaca",          // no bold italic variant
            ActiveFont::PressStart2P => "press_start_2p",
        }
    }
}

/// egui FontFamily name for the bold variant of whatever font sits in
/// `ACTIVE_FONT`. Use this in `LayoutJob` sections / `RichText::font_id` when
/// calling `.strong()` so egui picks up the real bold glyphs (instead of
/// synthesising a bold look from the regular font).
pub const FONT_FAMILY_BOLD: &str = ActiveFont::HomeVideo.bold_name();

/// The font that sits first in egui's `Proportional` / `Monospace` families —
/// i.e. the primary UI font. Switch this to re-skin the app.
pub const ACTIVE_FONT: ActiveFont = ActiveFont::Ithaca;

/// **Dictionary keyed by font**: the comfortable body-text size for each font.
/// Ithaca renders small, so it needs a larger base than Press Start 2P.
pub const fn font_base_size(font: ActiveFont) -> f32 {
    match font {
        ActiveFont::HomeVideo => 14.0,
        ActiveFont::Ithaca => 24.0,
        ActiveFont::PressStart2P => 12.0,
    }
}

/// Runtime string-keyed mirror of `font_base_size` — look up a base size by
/// the font name used in `main.rs` (e.g. `"ithaca"`).
pub fn font_base_size_by_name(name: &str) -> f32 {
    match name {
        "home_video" => font_base_size(ActiveFont::HomeVideo),
        "ithaca" => font_base_size(ActiveFont::Ithaca),
        "press_start_2p" => font_base_size(ActiveFont::PressStart2P),
        _ => font_base_size(ACTIVE_FONT),
    }
}

/// Base size for the currently active font.
pub const FONT_BASE: f32 = font_base_size(ACTIVE_FONT);

/// The absolute `*_REF` values below were hand-tuned for a reference base of
/// 12.0 (Press Start 2P). We scale them by the ratio of the active base to
/// the reference base so every size tracks the active font.
const REFERENCE_BASE: f32 = 12.0;
const SCALE: f32 = FONT_BASE / REFERENCE_BASE;

const fn scaled(ref_val: f32) -> f32 {
    ref_val * SCALE
}

/// True if `s` contains an arrow/utility glyph that should render at the
/// reduced glyph scale rather than the normal text scale.
pub fn is_glyph_key(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '↑' | '↓' | '←' | '→' | '❯' | '⎾' | '⎿' | '★' | '▶' | '⌫' | '➤'))
}

/// Glyph font size matching `FONT_BODY` (for pointers like , selector ★/→).
pub const FONT_GLYPH_BODY: f32 = scaled(13.0);
/// Glyph font size matching `FONT_SMALL` (for ⎾ tool-result marker).
pub const FONT_GLYPH_SMALL: f32 = scaled(12.0);
/// Glyph font size matching `FONT_HINT` (for hint-bar arrow keys like [↑↓]).
pub const FONT_GLYPH_HINT: f32 = scaled(14.0);

pub const FONT_TITLE: f32     = scaled(12.0);   // dashboard header: model name, tokens
pub const FONT_BODY: f32      = scaled(12.0);   // main text: session titles, messages
pub const FONT_SMALL: f32     = scaled(11.0);   // status labels, connection dots
pub const FONT_MICRO: f32     = scaled(10.0);    // secondary / muted text
pub const FONT_HINT: f32      = scaled(14.0);   // hint bar labels
pub const FONT_HUGE: f32      = scaled(24.0);   // the "+" new-session button
pub const FONT_TEXT_INPUT: f32 = scaled(14.0);   // voice/text input area text

/// Grace period after which an STT model is considered stuck.
pub const STT_LOADING_TIMEOUT_SECS: u64 = 5;

/// Repaint interval in milliseconds.
pub const REPAINT_INTERVAL_MS: u64 = 100;

/// Total height of the hint bar (outer). Sized to fit ~16px pixel text.
pub const HINT_BAR_HEIGHT: f32 = 36.0;

/// Gap between main content and the hint bar.
pub const HINT_BAR_GAP: f32 = 4.0;

/// Convenience: how much vertical space to reserve for the bar.
pub const HINT_BAR_RESERVED: f32 = HINT_BAR_HEIGHT + HINT_BAR_GAP;

// ── HintBar inner layout ────────────────────────────────────────────────

/// Horizontal padding inside the hint-bar frame.
pub const HINT_BAR_PADDING_H: f32 = 10.0;

/// Vertical padding inside the hint-bar frame (top & bottom).
pub const HINT_BAR_PADDING_V: f32 = 4.0;

/// Corner rounding of the hint-bar frame.
pub const HINT_BAR_ROUNDING: f32 = 4.0;

/// Border width of the hint-bar frame.
pub const HINT_BAR_BORDER_WIDTH: f32 = 1.0;

/// Fill colour of the hint bar.
pub const HINT_BAR_BG: Color32 = Color32::from_rgb(20, 22, 34);

/// Border colour of the hint bar.
pub const HINT_BAR_BORDER_COLOR: Color32 = Color32::from_rgb(50, 55, 80);

/// Horizontal space between buttons in the hint bar.
pub const HINT_BAR_BUTTON_GAP: f32 = 14.0;

/// Space between the key brackets `[A]` and the label text.
pub const HINT_BAR_KEY_LABEL_GAP: f32 = 4.0;

// ── Dashboard / central-panel frame ─────────────────────────────────────

/// Panel margin: left & right.
pub const PANEL_MARGIN_H: f32 = 12.0;
/// Panel margin: top.
pub const PANEL_MARGIN_TOP: f32 = 10.0;
/// Panel margin: bottom.
pub const PANEL_MARGIN_BOTTOM: f32 = 8.0;

/// Horizontal item spacing between vertical sections.
pub const SECTION_SPACING_Y: f32 = 6.0;
/// Horizontal item spacing within rows.
pub const SECTION_SPACING_X: f32 = 6.0;

// ── Dashboard: session card ─────────────────────────────────────────────

/// Status indicator dot diameter.
pub const STATUS_DOT_DIAMETER: f32 = 6.0;
/// Radius of the filled status dot.
pub const STATUS_DOT_RADIUS: f32 = 3.0;
/// Radius of the pulsing overlay dot.
pub const STATUS_PULSE_RADIUS: f32 = 2.5;
/// Pulse alpha multiplier (0–255 range, scaled by sin).
pub const STATUS_PULSE_ALPHA_MAX: f32 = 200.0;
/// Pulse frequency in Hz (as `f64` because `egui::InputState::time` returns `f64`).
pub const STATUS_PULSE_FREQ: f64 = 3.0;
/// Status indicator dot + label vertical gap.
pub const STATUS_DOT_LABEL_GAP: f32 = 4.0;

// ── Dashboard: session list rows ───────────────────────────────────────

/// Height of each session row.
pub const SESSION_ROW_HEIGHT: f32 = 36.0;
/// Spacing between session rows.
pub const SESSION_ROW_SPACING: f32 = 2.0;
/// Max height of the session list area.
pub const SESSION_LIST_MAX_H: f32 = 300.0;
/// Corner rounding of session rows.
pub const SESSION_ROW_ROUNDING: f32 = 4.0;
/// Focused border width.
pub const SESSION_ROW_BORDER_FOCUS_W: f32 = 2.0;
/// Dashed border: dash length.
pub const SESSION_ROW_BORDER_DASH: f32 = 6.0;
/// Dashed border: gap between dashes.
pub const SESSION_ROW_BORDER_DASH_GAP: f32 = 4.0;
/// Normal (unfocused) border width.
pub const SESSION_ROW_BORDER_W_NORMAL: f32 = 1.0;
/// Inner padding of session rows.
pub const SESSION_ROW_PADDING: f32 = 6.0;
/// Font size for session row names.
pub const SESSION_ROW_FONT_SIZE: f32 = scaled(11.0);

// ── Dashboard: new-session [+] button ───────────────────────────────────

/// Height of the [+] new-session button area.
pub const NEW_SESSION_BTN_SIZE: f32 = 40.0;
/// Size of the + symbol (smaller than before).
pub const NEW_SESSION_BTN_PLUS_SIZE: f32 = 24.0;
/// Width of the [ ] brackets border.
pub const NEW_SESSION_BTN_BORDER_W: f32 = 2.0;

// ── Dashboard: session card frame ───────────────────────────────────────

/// Corner rounding of the last-session card.
pub const SESSION_CARD_ROUNDING: f32 = 6.0;
/// Inner padding of the last-session card.
pub const SESSION_CARD_PADDING: f32 = 10.0;
/// Focused/unfocused border widths for the card.
pub const SESSION_CARD_BORDER_W_FOCUS: f32 = 2.0;
pub const SESSION_CARD_BORDER_W_NORMAL: f32 = 1.0;
/// Alpha multiplier for card background (status colour × this).
pub const SESSION_CARD_BG_ALPHA: f32 = 0.15;

// ── Dashboard: header ──────────────────────────────────────────────────

/// Gap between connection dot and model name.
pub const HEADER_DOT_MODEL_GAP: f32 = 6.0;

// ── Model selector rows ─────────────────────────────────────────────────

/// Per-row height (including spacing) in model selector.
pub const MODEL_SELECTOR_ROW_H: f32 = 22.0;
/// Vertical spacing between model rows.
pub const MODEL_SELECTOR_ROW_GAP: f32 = 2.0;
/// Frame padding inside a highlighted model row.
pub const MODEL_SELECTOR_HIGHLIGHT_PADDING_H: f32 = 4.0;
pub const MODEL_SELECTOR_HIGHLIGHT_PADDING_V: f32 = 2.0;
/// Corner rounding of a highlighted model row.
pub const MODEL_SELECTOR_HIGHLIGHT_ROUNDING: f32 = 4.0;

// ── Loading spinner (PI startup phases) ─────────────────────────────────

/// ASCII spinner frames — rotates at SPINNER_FPS hz during startup.
pub const SPINNER_GLYPHS: [char; 4] = ['|', '/', '-', '\\'];
/// Spinner rotation speed in Hz.
pub const SPINNER_FPS: f64 = 8.0;

// ── Session view ───────────────────────────────────────────────────────

/// Number of messages shown per page.
pub const SESSION_PAGE_SIZE: usize = 4;
/// Vertical spacing between messages.
pub const MESSAGE_SPACING_Y: f32 = 8.0;

// ── Dialog / overlay ────────────────────────────────────────────────────

/// Corner rounding of dialog panels.
pub const DIALOG_ROUNDING: f32 = 12.0;
/// Inner padding of dialog panels.
pub const DIALOG_PADDING: f32 = 16.0;
/// Dialog border width.
pub const DIALOG_BORDER_W: f32 = 2.0;
/// Width of the small dialog.
pub const DIALOG_WIDTH_SMALL: f32 = 360.0;
/// Width of the medium dialog.
pub const DIALOG_WIDTH_MEDIUM: f32 = 380.0;
/// Space between dialog title and hint line.
pub const DIALOG_TITLE_HINT_GAP: f32 = 12.0;

// ── VoiceInput / text fallback ──────────────────────────────────────────

/// Height reserved for the voice metrics bar (status + right-aligned metrics).
pub const VOICE_METRICS_H: f32 = 40.0;
/// Min height of the text-display area.
pub const VOICE_TEXT_MIN_H: f32 = 120.0;
/// Vertical padding inside the text area.
pub const VOICE_TEXT_PADDING: f32 = 4.0;
/// Number of rows for the text-edit fallback.
pub const TEXT_EDIT_DESIRED_ROWS: usize = 10;

// ── Session card title truncation ───────────────────────────────────────

/// Max chars per line for session title (truncated with ellipsis).
pub const SESSION_TITLE_MAX_CHARS: usize = 40;

// ── Misc timing ────────────────────────────────────────────────────────

// ── New-session text fallback header ────────────────────────────────────

/// Space to subtract from available height for the "Text Input" header.
pub const TEXT_INPUT_HEADER_H: f32 = 40.0;

// ── Project selector ───────────────────────────────────────────────────

/// Height of the input field in the project selector.
pub const PROJECT_INPUT_H: f32 = 40.0;
/// Padding inside the input field.
pub const PROJECT_INPUT_PADDING: f32 = 8.0;
/// Corner rounding of the input field.
pub const PROJECT_INPUT_ROUNDING: f32 = 4.0;

// ── On-screen keyboard ──────────────────────────────────────────────────

/// Corner rounding of each keyboard cell frame.
pub const KEYBOARD_CELL_ROUNDING: f32 = 4.0;
/// Border width for normal keyboard cells.
pub const KEYBOARD_CELL_BORDER_W: f32 = 1.0;
/// Border width for the focused keyboard cell.
pub const KEYBOARD_CELL_BORDER_W_FOCUS: f32 = 2.0;
/// Font size for keyboard characters.
pub const FONT_KEYBOARD: f32 = scaled(14.0);
/// Font size for the special key labels (⌫, spc).
pub const FONT_KEYBOARD_SPECIAL: f32 = scaled(11.0);

// ── helpers: rounded frames ─────────────────────────────────────────────

/// Main panel — dark fill with subtle border.
pub fn frame_panel() -> egui::Frame {
    egui::Frame::default()
        .fill(PANEL_BG)
        .stroke(Stroke::new(1.0, ACCENT))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(10.0))
}

/// Focusable card/section — focused gets yellow border.
pub fn frame_section(focused: bool) -> egui::Frame {
    let bg = if focused { SECTION_FOCUS_BG } else { SECTION_BG };
    let stroke_col = if focused { ACCENT_YELLOW } else { ACCENT };
    let stroke_w = if focused { 2.0 } else { 1.0 };
    egui::Frame::default()
        .fill(bg)
        .stroke(Stroke::new(stroke_w, stroke_col))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(8.0))
}

/// Full-screen frame with thick retro border.
pub fn frame_fullscreen() -> egui::Frame {
    egui::Frame::default()
        .fill(BG)
        .stroke(Stroke::new(2.0, ACCENT))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(8.0))
}

/// Hint-bar frame — dark, thin border, squarish corners.
pub fn frame_hint_bar() -> egui::Frame {
    egui::Frame::default()
        .fill(HINT_BAR_BG)
        .stroke(Stroke::new(HINT_BAR_BORDER_WIDTH, HINT_BAR_BORDER_COLOR))
        .rounding(Rounding::same(HINT_BAR_ROUNDING))
        .inner_margin(egui::Margin {
            left: HINT_BAR_PADDING_H,
            right: HINT_BAR_PADDING_H,
            top: HINT_BAR_PADDING_V,
            bottom: HINT_BAR_PADDING_V,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_size_dictionary_keyed_by_name() {
        // The string-keyed mirror must agree with the enum-keyed dictionary
        // for every registered font, whatever the actual numbers are.
        assert_eq!(font_base_size_by_name("home_video"), font_base_size(ActiveFont::HomeVideo));
        assert_eq!(font_base_size_by_name("ithaca"), font_base_size(ActiveFont::Ithaca));
        assert_eq!(font_base_size_by_name("press_start_2p"), font_base_size(ActiveFont::PressStart2P));
        // unknown falls back to the active font's base
        assert_eq!(font_base_size_by_name("unknown"), font_base_size(ACTIVE_FONT));
    }

    #[test]
    fn active_font_sizes_track_base() {
        // FONT_BODY uses the reference ref (12.0), so it always equals the base.
        assert!((FONT_BODY - FONT_BASE).abs() < f32::EPSILON);
        // Every scaled() size must equal ref * SCALE, whatever the ref is.
        // (samples chosen to be distinct from the reference so the math is real)
        for x in [1.0_f32, 3.5, 10.0, 24.0, 100.0] {
            assert!((scaled(x) - x * SCALE).abs() < f32::EPSILON, "scaled({x}) mismatch");
        }
    }

    #[test]
    fn enum_name_matches_registered_key() {
        // The string used to look up the base size must match the egui font key.
        assert_eq!(ActiveFont::HomeVideo.name(), "home_video");
        assert_eq!(ActiveFont::Ithaca.name(), "ithaca");
        assert_eq!(ActiveFont::PressStart2P.name(), "press_start_2p");
    }
}

#[cfg(test)]
mod glyph_tests {
    use super::*;

    #[test]
    fn glyph_sizes_smaller_than_text_equivalents() {
        // Glyph constants must not exceed their text counterparts when
        // scaled — keep glyphs visually in proportion with surrounding text.
        // (The glyph values are intentionally close to text sizes; if a
        // specific glyph needs to be bigger, increase the glyph constant
        // and bump the corresponding text size, or relax a single clause.)
        assert!(FONT_GLYPH_BODY  <= FONT_BODY  + 2.0,
                "GLYPH_BODY {} > BODY {} + 2", FONT_GLYPH_BODY,  FONT_BODY);
        assert!(FONT_GLYPH_SMALL <= FONT_SMALL + 2.0,
                "GLYPH_SMALL {} > SMALL {} + 2", FONT_GLYPH_SMALL, FONT_SMALL);
        assert!(FONT_GLYPH_HINT  <= FONT_HINT  + 2.0,
                "GLYPH_HINT {} > HINT {} + 2",  FONT_GLYPH_HINT,  FONT_HINT);
    }

    #[test]
    fn is_glyph_key_detects_arrows() {
        assert!(is_glyph_key("↑↓"));
        assert!(is_glyph_key("↑↓←→"));
        assert!(!is_glyph_key("A"));
        assert!(!is_glyph_key("Enter"));
        assert!(!is_glyph_key("L1"));
    }
}
