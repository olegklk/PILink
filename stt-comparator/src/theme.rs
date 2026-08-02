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
pub const USER_MSG_BG: Color32  = Color32::from_rgb(50, 62, 104);   // bluish tint for user messages

pub const WHITE: Color32         = Color32::from_rgb(240, 245, 255);  // soft white
pub const MUTED: Color32         = Color32::from_rgb(148, 163, 184);
pub const DIM: Color32           = Color32::from_rgb(100, 110, 130);

/// Background of the Mac text-input field (TextEdit).  Solid black so the
/// white typed text reads like a classic console input.
pub const TEXT_INPUT_BG: Color32 = Color32::from_rgb(8, 8, 12);

// ─ session status colours ───────────────────────────────────────────
pub const STATUS_WORKING: Color32  = Color32::from_rgb(59, 130, 246);   // blue
pub const STATUS_WAITING: Color32  = Color32::from_rgb(168, 85, 247);   // purple
pub const STATUS_DONE: Color32     = Color32::from_rgb(96, 220, 250);    // green

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Font system
//
// Each font family gets its own `base_size` (tuned to the TTF metrics) and
// is used at a set of "roles", each carrying a *multiplier* off that base.
// Role multipliers are the same across families so the visual hierarchy is
// preserved when you swap fonts.
//
// To change any font:
//   1. Drop the TTF into `assets/fonts/`
//   2. Update the `include_bytes!` in `main.rs` and the `family_name` strings
//   3. Adjust `base_size` if the font renders at a different visual scale
//   — all role-derived constants (FONT_BODY, FONT_TITLE, etc.) update automatically.
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

// ── Font roles (multipliers relative to 12.0 reference) ───────────────
//
// The old system scaled every size from a single reference base of 12.0
// (Press Start 2P) and a global `FONT_BASE`.  The new system keeps the
// same ratios but expresses them as `ref / 12.0` so that each font
// family can have its own `base_size` and all sizes track automatically.
//
// To preserve old pixel values with FONT_BASE = 16.0:
//   font_title  = 12 * (16/12) = 16.0  →  Role::Title   mult = 1.0
//   font_body   = 12 * (16/12) = 16.0  →  Role::Body    mult = 1.0
//   font_small  = 11 * (16/12) = 14.67 →  Role::Small   mult = 11/12
//   font_hint   = 14 * (16/12) = 18.67 →  Role::Hint    mult = 14/12
//   font_huge   = 24 * (16/12) = 32.0  →  Role::Huge    mult = 24/12
//   font_gly_body = 13 * (16/12) = 17.33 → mult = 13/12
//
// New: headings use a DIFFERENT font (Ithaca) at HEADING base_size with
// mult = 18/12 = 1.5, so that font-title = HEADING.base * 1.5.

/// Role = usage context.  `mult()` returns ref / 12.0 for the old font;
/// headings use the HEADING family with mult = 18/12.
///
/// Where each role is used in the application:
///
/// - **Body** — message body (assistant/user/tool/system), model-selector
///   row labels, dashboard session-title text, code-block text,
///   glyph small  [font_body, font_glyph_small, msg_font_id(Body)]
///
/// - **Small** — session-row font, keyboard special labels (⌫, spc),
///   hint-bar key size (non-glyph keys like [A], [B]),
///   tool-result / system-message small text  [font_small, font_keyboard_special,
///   session_row_font_size, hint_bar key_size]
///
/// - **Micro** — muted secondary text (font_micro)
///
/// - **Title** — backward-compatible alias for Body; UI-chrome section
///   titles that keep the same size as body text  [font_title]
///
/// - **Heading** — **screen-header titles, dialog titles, model-selector
///   availability text** — uses HEADING font (Ithaca) at 1.5× base,
///   yielding 27px  [font_headline, heading_font_id(Heading)]
///
/// - **Hint** — hint-bar key label text, keyboard characters,
///   text-input area text, glyph hint  [font_hint, font_keyboard,
///   font_text_input, font_glyph_hint, hint_bar key_size]
///
/// - **Huge** — the [+] new-session button  [font_huge]
///
/// - **Keycap** — keyboard characters (same ratio as Small but keyed
///   separately so it can be decoupled later)  [font_keyboard_special]
///
/// - **KeycapGlyph** — arrow glyph characters in hint-bar keys
///   (↑↓←→, ❯, ⎾, ★, ▶, ⎾)  [font_glyph_body, hint_bar key_size]
///
/// - **InputText** — voice/text input area  [font_text_input]
///
/// - **Code** — code-block / inline-code text in session messages
///   (Monospace family, not affected by FontFamilyDef)

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FontSizeRole {
    Body,
    Small,
    Micro,
    Title,
    Heading,
    Hint,
    Huge,
    Keycap,
    KeycapGlyph,
    InputText,
    Code,
}

// Reference value 12.0 = Press Start 2P base.  All ratios below preserve
// the old `scaled()` output exactly when FONT_BASE = 16.0.
impl FontSizeRole {
    pub const fn mult(self) -> f32 {
        match self {
            // ── UI font (F77 Minecraft, base 16.0) ────────────────
            FontSizeRole::Body           => 1.0,          // ref 12 → 12/12 · font_body, font_glyph_small
            FontSizeRole::Small          => 11.0 / 12.0,  // ref 11 · font_small, session_row, kb_special
            FontSizeRole::Micro          => 10.0 / 12.0,  // ref 10 · font_micro (muted text)
            FontSizeRole::Title          => 1.0,          // ref 12 · font_title (UI section title)
            FontSizeRole::Hint           => 14.0 / 12.0,  // ref 14 · font_hint, font_keyboard, glyph_hint
            FontSizeRole::Huge           => 24.0 / 12.0,  // ref 24 · font_huge ([+] button)
            FontSizeRole::Keycap         => 11.0 / 12.0,  // ref 11 · font_keyboard_special
            FontSizeRole::KeycapGlyph    => 13.0 / 12.0,  // ref 13 · font_glyph_body (❯, ↑↓)
            FontSizeRole::InputText      => 14.0 / 12.0,  // ref 14 · font_text_input
            FontSizeRole::Code           => 12.0 / 12.0,  // ref 12 · code blocks (Monospace)
            // ── Heading font (Ithaca, base 18.0) ───────────────────
            FontSizeRole::Heading        => 18.0 / 12.0,  // ref 18 → 1.5 · font_headline, screen_header
        }
    }
}

/// Represents one registered font family with its own `base_size` and bold
/// variant.  All derived constants (`BODY`, `TITLE`, etc.) are computed as
/// `base_size * role_multiplier`.
pub struct FontFamilyDef {
    /// Base size for this font (tuned to the TTF: different fonts render
    /// comfortably at quite different pixel sizes).
    pub base: f32,
    /// Registered egui `FontFamily::Name(...)` key.
    pub family: &'static str,
    /// Name of the bold variant (separate egui family).
    pub bold: &'static str,
}

impl FontFamilyDef {
    /// Absolute pixel size for a given role.
    pub const fn size(self, role: FontSizeRole) -> f32 {
        self.base * role.mult()
    }

    /// `FontId` for the regular variant at `role` size.
    pub fn font_id_at(self, role: FontSizeRole) -> egui::FontId {
        egui::FontId::new(self.base * role.mult(), egui::FontFamily::Name(self.family.into()))
    }

    /// `FontId` for the bold variant at `role` size.
    pub fn bold_font_id_at(self, role: FontSizeRole) -> egui::FontId {
        egui::FontId::new(self.base * role.mult(), egui::FontFamily::Name(self.bold.into()))
    }
}

// ── UI font family (F77 Minecraft — UI chrome) ─────────────────────────
//
//   Used for: hint-bar, dashboard, selector rows, keyboard labels.
//   Bold variant = default Proportional synthesized bold (no real glyphs).
pub const UI: FontFamilyDef = FontFamilyDef {
    base: 16.0,
    family: "UiFont",
    bold: "UiFont_bold",
};

// ── Heading aggregator ─────────────────────────────────────────────────
//
//   Heading uses a SEPARATE TTF (Ithaca) with its own base_size so it
//   renders at the right visual scale when used for large text.
pub const HEADING: FontFamilyDef = FontFamilyDef {
    base: 16.0,
    family: "UiHeadingFont",
    bold: "UiHeadingFont",      // Ithaca is the bold variant itself
};

// ── Message font family (HomeVideo — session messages) ──────────────────
//
//   Used for: assistant / user / tool / system message body and headings
//   inside assistant markdown.
pub const MSG: FontFamilyDef = FontFamilyDef {
    base: 16.0,
    family: "msg_regular",
    bold: "msg_bold",
};

/// Alias: the message-family heading variant is the same as the message bold.
pub const MSG_HEADING: FontFamilyDef = FontFamilyDef {
    base: 16.0,
    family: "msg_heading",
    bold: "msg_heading",         // real heading glyphs
};

// ── Backward-compatible aliases for message font family names ────────────
//    Used in LayoutJob sections that build `FontFamily::Name(...)` directly.
//    Prefer `msg_font_id(Role)` / `msg_font_id_bold(Role)` for new code.
pub const MSG_FONT_FAMILY: &str = MSG.family;
pub const MSG_FONT_FAMILY_BOLD: &str = MSG.bold;
pub const MSG_FONT_FAMILY_ITALIC: &str = MSG.family;   // synthesised italic
pub const MSG_FONT_FAMILY_SYMBOLS: &str = MSG.family;   // symbols = regular

// ── UI font size constants ─────────────────────────────────────────────
//   All derived from UI.base (16.0) × role mult (preserves old scaled() values).
//   Old: FONT_BASE = 16.0, REFERENCE_BASE = 12.0, SCALE = 16/12 ≈ 1.333.
//
//   FontSizeRole::Body    mult = 1.0   → 16.0
//   FontSizeRole::Small   mult = 11/12 → 14.667
//   FontSizeRole::Micro   mult = 10/12 → 13.333
//   FontSizeRole::Hint    mult = 14/12 → 18.667
//   FontSizeRole::Huge    mult = 24/12 → 32.0
//   FontSizeRole::Title   mult = 1.0   → 16.0  (backward compat)
//   FontSizeRole::Heading mult = 18/12 → 24.0  (screen-header: uses HEADING font)
//   FontSizeRole::KeycapGlyph mult = 13/12 → 17.333 (glyph body)
pub const FONT_TITLE: f32             = UI.size(FontSizeRole::Title);          // 16.0
pub const FONT_BODY: f32              = UI.size(FontSizeRole::Body);           // 16.0
pub const FONT_SMALL: f32             = UI.size(FontSizeRole::Small);          // 14.667
pub const FONT_MICRO: f32             = UI.size(FontSizeRole::Micro);          // 13.333
pub const FONT_HINT: f32              = UI.size(FontSizeRole::Hint);           // 18.667
pub const FONT_HUGE: f32              = UI.size(FontSizeRole::Huge);           // 32.0
pub const FONT_TEXT_INPUT: f32        = UI.size(FontSizeRole::InputText);      // 18.667
pub const FONT_KEYBOARD: f32         = UI.size(FontSizeRole::Hint);           // 18.667
pub const FONT_KEYBOARD_SPECIAL: f32 = UI.size(FontSizeRole::Small);          // 14.667
pub const SESSION_ROW_FONT_SIZE: f32  = UI.size(FontSizeRole::Small);          // 14.667

/// Screen-header / dialog title size (uses HEADING font at Heading role).
/// Heading role mult = 18/12 = 1.5; HEADING.base = 18.0 → 27.0px.
pub const FONT_HEADLINE: f32 = HEADING.size(FontSizeRole::Heading);  // 27.0

// ── Glyph constants ─────────────────────────────────────────────────────
pub const FONT_GLYPH_BODY: f32  = UI.size(FontSizeRole::KeycapGlyph);  // 17.333
pub const FONT_GLYPH_SMALL: f32 = UI.size(FontSizeRole::Body);         // 16.0
pub const FONT_GLYPH_HINT: f32  = UI.size(FontSizeRole::Hint);        // 18.667

// ── is_glyph_key: detect decorative arrow characters ───────────────────
pub fn is_glyph_key(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '↑' | '↓' | '←' | '→' | '❯' | '⎾' | '⎿' | '★' | '▶' | '⌫' | '➤'))
}

// ── FontId helpers (use in LayoutJob / RichText::font) ──────────────────

/// UI-font `FontId` at the given role.
pub fn ui_font_id(role: FontSizeRole) -> egui::FontId {
    UI.font_id_at(role)
}

/// UI-heading-font `FontId` at the given role (Ithaca for headlines).
pub fn heading_font_id(role: FontSizeRole) -> egui::FontId {
    HEADING.font_id_at(role)
}

/// Message regular `FontId` at the given role.
pub fn msg_font_id(role: FontSizeRole) -> egui::FontId {
    MSG.font_id_at(role)
}

/// Message bold `FontId` at the given role.
pub fn msg_font_id_bold(role: FontSizeRole) -> egui::FontId {
    MSG.bold_font_id_at(role)
}

/// Message italic `FontId` at the given role.
pub fn msg_font_id_italic(role: FontSizeRole) -> egui::FontId {
    MSG.font_id_at(role) // italic uses the same family, egui synthesises slant
}

/// Message symbols `FontId` at the given role.
pub fn msg_font_id_symbols(role: FontSizeRole) -> egui::FontId {
    MSG.font_id_at(role) // symbols = same family (or could be a separate family)
}

// ── Grace period after which an STT model is considered stuck.
pub const STT_LOADING_TIMEOUT_SECS: u64 = 5;

// ── Repaint interval in milliseconds.
pub const REPAINT_INTERVAL_MS: u64 = 100;

// ── Total height of the hint bar (outer). Sized to fit ~16px pixel text.
pub const HINT_BAR_HEIGHT: f32 = 36.0;

// ── Gap between main content and the hint bar.
pub const HINT_BAR_GAP: f32 = 4.0;

// ── Convenience: how much vertical space to reserve for the bar.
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
pub const SESSION_ROW_BORDER_W_NORMAL: f32 = 2.0;
/// Inner padding of session rows.
pub const SESSION_ROW_PADDING: f32 = 6.0;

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
    fn ui_font_size_roles() {
        // Size should equal base × mult, computed at compile time
        // UI.base=16.0, Body mult=1.0 → FONT_BODY=16.0
        assert!((FONT_BODY - UI.base * FontSizeRole::Body.mult()).abs() < f32::EPSILON);
        // FONT_TITLE = UI.base * Title mult (1.0) = 16.0
        assert!((FONT_TITLE - 16.0 * 1.0).abs() < f32::EPSILON);
        // FONT_HEADLINE = HEADING.base * Heading mult (18/12=1.5) = 24.0
        assert!((FONT_HEADLINE - 16.0 * 1.5).abs() < f32::EPSILON);
    }

    #[test]
    fn msg_font_heading_size() {
        // Headings inside assistant markdown use MSG_HEADING
        let h1 = MSG_HEADING.size(FontSizeRole::Heading);   // 18 × 1.5 = 27
        let body = MSG.size(FontSizeRole::Body);             // 16 × 1.0 = 16
        assert!(h1 > body, "heading ({h1}) must be larger than body ({body})");
    }

    #[test]
    fn glyph_sizes_larger_than_body() {
        // Glyph sizes should be slightly larger than body so arrows are visible
        assert!(FONT_GLYPH_BODY  >= FONT_BODY,  "glyph body < body");
        assert!(FONT_GLYPH_HINT  >= FONT_HINT,  "glyph hint < hint");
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