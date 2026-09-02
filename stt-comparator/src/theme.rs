// PI Link — visual theme constants (colors, fonts, styles).
//
// Centralised so that every mode (Dashboard, NewSession, SessionView, etc.)
// agrees on the palette.

use egui::{Color32, Rounding, Stroke};

// ── screen ──────────────────────────────────────────────────────────────
pub const SCREEN_W: f32 = 640.0;
pub const SCREEN_H: f32 = 480.0;

// ─ palette (dark retro console, slight cyan tint) ──────────────────────
pub const BG: Color32 = Color32::from_rgb(18, 20, 28);
pub const PANEL_BG: Color32 = Color32::from_rgb(28, 32, 44);
pub const SECTION_BG: Color32 = Color32::from_rgb(35, 40, 55);
pub const SECTION_FOCUS_BG: Color32 = Color32::from_rgb(50, 55, 75);

// ─ accent colours ──────────────────────────────────────────────────────
pub const ACCENT: Color32 = Color32::from_rgb(96, 220, 250); // cyan — retro LCD
pub const ACCENT_RED: Color32 = Color32::from_rgb(239, 68, 68);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(150, 210, 150);
pub const ACCENT_YELLOW: Color32 = Color32::from_rgb(251, 220, 36); // warm gold
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(200, 150, 200);
pub const USER_MSG_BG: Color32 = Color32::from_rgb(6, 120, 150); // bluish tint for user messages

pub const WHITE: Color32 = Color32::from_rgb(240, 245, 255); // soft white
pub const MUTED: Color32 = Color32::from_rgb(148, 163, 184);
pub const DIM: Color32 = Color32::from_rgb(100, 110, 130);

/// Background of the Mac text-input field (TextEdit).  Solid black so the
/// white typed text reads like a classic console input.
pub const TEXT_INPUT_BG: Color32 = Color32::from_rgb(8, 8, 12);

// ─ session status colours ───────────────────────────────────────────
pub const STATUS_WORKING: Color32 = Color32::from_rgb(59, 130, 246); // blue
pub const STATUS_WAITING: Color32 = Color32::from_rgb(168, 85, 247); // purple
pub const STATUS_DONE: Color32 = Color32::from_rgb(96, 220, 250); // green

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// Font system
//
// Four independent font groups, each with its own font file(s) and scale
// multipliers.  To swap a font:
//   1. Replace the TTF in assets/fonts/
//   2. Update include_bytes! in main.rs
//   3. If the new font renders larger/smaller, adjust its `base` below
//   4. Fine-tune per-context scale multipliers if needed
//
// Groups:
//   msg      — session history (regular/bold/italic + per-message-type scales)
//   ui       — app chrome (one font, main/dim scales)
//   header   — screen headers (one font, one scale)
//   hint_bar — hint bar (one font, key/label scales)
//
// Note: code blocks use FontFamily::Monospace which is registered as the
// UI font, so msg.code scale multiplies ui.font.base (not msg.regular.base).
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// One font file with its tuned base pixel size.
///
/// `base` is the pixel size at which this font looks comfortable at scale=1.0.
/// When you swap to a font with different glyph metrics (taller/shorter glyphs),
/// adjust `base` — all sizes that reference this font scale proportionally.
#[derive(Clone, Copy)]
pub struct FontSpec {
    /// egui `FontFamily::Name` key — must match the registration in main.rs.
    pub family: &'static str,
    /// Base pixel size, tuned so that scale=1.0 looks comfortable.
    pub base: f32,
}

impl FontSpec {
    /// Pixel size at the given scale.
    pub const fn size(self, scale: f32) -> f32 {
        self.base * scale
    }

    /// `FontId` with `FontFamily::Name(self.family)` at the given scale.
    pub fn font_id(self, scale: f32) -> egui::FontId {
        egui::FontId::new(
            self.base * scale,
            egui::FontFamily::Name(self.family.into()),
        )
    }
}

// ── Session history fonts ────────────────────────────────────────────────
//
// regular / bold / italic font files for message text.
// Each context has its own scale multiplier off regular.base.

pub struct MsgFonts {
    pub regular: FontSpec,
    pub bold: FontSpec,
    pub italic: FontSpec,
    pub mono: FontSpec,
    pub heading: FontSpec,

    // Scale multipliers — all × regular.base unless noted otherwise.
    pub user: f32,        // user message body + ❯ prefix glyph
    pub assistant: f32,   // assistant markdown body text
    pub tool: f32,        // tool call text
    pub tool_result: f32, // tool result text
    pub system: f32,      // system messages (⚙ tool calls, status text)
    pub thinking: f32,    // thinking blocks
    pub table: f32,       // table cells
    /// × ui.font.base (code blocks use FontFamily::Monospace = UI font).
    pub code: f32,
    /// × regular.base — inline code inside paragraphs (e.g. `Spacer()`).
    /// Monospace = UI font which renders visually larger at the same px,
    /// so this defaults slightly below 1.0 to compensate.
    pub inline_code: f32,
    /// × bold.base — inline bold inside paragraphs (e.g. **bold**).
    /// Separate from `assistant` so bold can be tuned independently.
    pub inline_bold: f32,
    /// Mac text-input field (TextEdit multiline). Scaled relative to main.
    pub text_input: f32,
    // Markdown heading scales — × bold.base.
    pub heading_h1: f32,
    pub heading_h2: f32,
    pub heading_h3: f32,
}

impl MsgFonts {
    /// Regular text FontId at the given scale.
    pub fn regular_id(&self, scale: f32) -> egui::FontId {
        self.regular.font_id(scale)
    }
    /// Bold text FontId at the given scale.
    pub fn bold_id(&self, scale: f32) -> egui::FontId {
        self.bold.font_id(scale)
    }
    /// Italic text FontId at the given scale.
    pub fn italic_id(&self, scale: f32) -> egui::FontId {
        self.italic.font_id(scale)
    }
    /// Body text size for assistant messages (most common message size).
    pub fn body_size(&self) -> f32 {
        self.regular.size(self.assistant)
    }
    /// Mono text size for code blocks.
    pub fn mono_size(&self) -> f32 {
        self.mono.size(self.code)
    }
    /// Text Input size.
    pub fn text_input_size(&self) -> f32 {
        self.regular.size(self.text_input)
    }
    /// Heading text size for H1, H2, H3 in markdown.
    pub fn heading_size(&self) -> f32 {
        self.heading.size(self.code)
    }
}

// ── UI chrome fonts ──────────────────────────────────────────────────────
//
// One font, two scales: main (prominent text) and dim (muted/secondary).

pub struct UiFonts {
    pub font: FontSpec,
    /// Project names, session names, dialog text, keyboard, [+] button.
    pub main: f32,
    /// Paths, muted secondary text, session row dates.
    pub dim: f32,
    /// Mac text-input field (TextEdit multiline). Scaled relative to main.
    pub text_input: f32,
    /// Provider/Model selector rows — 2pt larger than `main` for
    /// better readability on the selection screens.
    pub selector: f32,
}

impl UiFonts {
    /// Main text pixel size.
    pub fn main_size(&self) -> f32 {
        self.font.size(self.main)
    }
    /// Dim text pixel size.
    pub fn dim_size(&self) -> f32 {
        self.font.size(self.dim)
    }
    /// Text-input field pixel size.
    pub fn text_input_size(&self) -> f32 {
        self.font.size(self.text_input)
    }
    /// Provider/Model selector list pixel size (2 px larger than main).
    pub fn selector_size(&self) -> f32 {
        self.font.size(self.selector)
    }
    /// `FontId::proportional` at main size (Proportional = UI font).
    pub fn main_font_id(&self) -> egui::FontId {
        egui::FontId::proportional(self.main_size())
    }
    /// `FontId::proportional` at dim size.
    pub fn dim_font_id(&self) -> egui::FontId {
        egui::FontId::proportional(self.dim_size())
    }
    /// `FontId::proportional` at text-input size.
    pub fn text_input_font_id(&self) -> egui::FontId {
        egui::FontId::proportional(self.text_input_size())
    }
}

// ── Screen header fonts ──────────────────────────────────────────────────
//
// One font, one scale.  Headers never switch to bold/italic — whatever
// font you set here is what all headers render with.

pub struct HeaderFonts {
    pub font: FontSpec,
    pub scale: f32,
}

impl HeaderFonts {
    /// Header FontId at configured scale.
    pub fn font_id(&self) -> egui::FontId {
        self.font.font_id(self.scale)
    }
    /// Header pixel size.
    pub fn size(&self) -> f32 {
        self.font.size(self.scale)
    }
}

// ── HintBar fonts ────────────────────────────────────────────────────────
//
// Can use the same font as UI or a completely different one.
// Two scales: key brackets and label text.

pub struct HintBarFonts {
    pub font: FontSpec,
    /// Key brackets: [A], [↑↓], [Enter], etc.
    pub key: f32,
    /// Label text: Select, Back, pgUp, etc.
    pub label: f32,
}

impl HintBarFonts {
    /// Key bracket pixel size.
    pub fn key_size(&self) -> f32 {
        self.font.size(self.key)
    }
    /// Label text pixel size.
    pub fn label_size(&self) -> f32 {
        self.font.size(self.label)
    }
}

// ── Master config ────────────────────────────────────────────────────────

pub struct FontConfig {
    pub msg: MsgFonts,
    pub ui: UiFonts,
    pub header: HeaderFonts,
    pub hint_bar: HintBarFonts,
}

/// Global font configuration — the single place to adjust after changing
/// font files in main.rs.
///
/// Default pixel sizes produced by this config:
///
/// | Context                | Formula                    |
/// |------------------------|----------------------------|
/// | Message body (user/asst)| msg.regular.base × K      |
/// | Tool / system / thinking| msg.regular.base × k      |
/// | Code blocks            | ui.font.base × k           |
/// | Markdown H1            | msg.bold.base × k          |
/// | Markdown H2            | msg.bold.base × k          |
/// | Markdown H3            | msg.bold.base × k          |
/// | UI main                | ui.font.base × k           |
/// | UI dim                 | ui.font.base × k           |
/// | Header                 | header.font.base × k       |
/// | HintBar key/label      | hint_bar.font.base × k     |
/// | Text-input field (Mac) | ui.font.base × k           |
pub const FONTS: FontConfig = FontConfig {
    msg: MsgFonts {
        regular: FontSpec {
            family: "msg_regular",
            base: 16.0,
        },
        bold: FontSpec {
            family: "msg_bold",
            base: 16.0,
        },
        italic: FontSpec {
            family: "msg_italic",
            base: 16.0,
        },
        mono: FontSpec {
            family: "msg_mono",
            base: 16.0,
        },
        heading: FontSpec {
            family: "msg_heading",
            base: 16.0,
        },

        user: 1.5,
        assistant: 1.5,
        tool: 1.8,
        tool_result: 1.3,
        system: 1.2,
        thinking: 1.4,
        table: 1.4,
        code: 1.3,
        inline_code: 1.5, // × regular.base (Monospace renders larger visually)
        inline_bold: 1.5, // × bold.base (same as regular body by default)
        text_input: 1.8,  // × bold.base (same as regular body by default)
        heading_h1: 2.0,
        heading_h2: 1.8,
        heading_h3: 1.6,
    },
    ui: UiFonts {
        font: FontSpec {
            family: "UiFont",
            base: 18.0,
        },
        main: 1.0,
        dim: 0.85,
        text_input: 1.2,       // Mac text-input field
        selector: 20.0 / 18.0, // 18px + 2 = 20px (provider/model selector rows)
    },
    header: HeaderFonts {
        font: FontSpec {
            family: "UiHeadingFont",
            base: 20.0,
        },
        scale: 1.3,
    },
    hint_bar: HintBarFonts {
        font: FontSpec {
            family: "UiFont",
            base: 18.0,
        },
        key: 1.0,
        label: 1.0,
    },
};

/// Detect decorative arrow/glyph characters in key labels.
pub fn is_glyph_key(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '↑' | '↓' | '←' | '→' | '❯' | '⎾' | '⎿' | '★' | '▶' | '⌫' | '➤'
        )
    })
}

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

/// Distance from the right screen edge to the scrollbar.
/// ScrollArea rects are extended past the content area so the
/// scrollbar sits this many pixels from the panel/screen edge.
pub const SCROLLBAR_MARGIN: f32 = 4.0;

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

// ── SessionView header zones ──────────────────────────────────────────

/// Total height of the SessionView multi-zone header.
pub const SESSION_HEADER_H: f32 = 140.0;
/// Size of the center status image (square).
pub const SESSION_HEADER_IMG_SIZE: f32 = 125.0;
/// Border width for header zone rectangles.
pub const SESSION_HEADER_BORDER_W: f32 = 2.0;
/// Corner rounding for header zone rectangles.
pub const SESSION_HEADER_ROUNDING: f32 = 6.0;
/// Inner padding inside header zone rectangles.
pub const SESSION_HEADER_PAD: f32 = 6.0;
/// Gap between the three header columns.
pub const SESSION_HEADER_GAP: f32 = 4.0;
/// Number of focusable zones in the session header (model, thinking, none).
pub const SESSION_HEADER_FOCUS_COUNT: usize = 3;
/// Index of the "no focus" zone — no header cell is highlighted.
/// Used as the default whenever SessionView is entered.
pub const SESSION_HEADER_FOCUS_NONE: usize = 2;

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
    let bg = if focused {
        SECTION_FOCUS_BG
    } else {
        SECTION_BG
    };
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
    fn font_config_sizes() {
        // msg body = 16.0 * 1.0 = 16.0
        assert!((FONTS.msg.body_size() - 16.0).abs() < f32::EPSILON);
        // header = 20.0 * 1.35 = 27.0
        assert!((FONTS.header.size() - 27.0).abs() < f32::EPSILON);
        // ui main = 18.0 * 1.0 = 18.0
        assert!((FONTS.ui.main_size() - 18.0).abs() < f32::EPSILON);
        // ui selector = 18.0 * (20/18) = 20.0 (2px larger than main)
        assert!((FONTS.ui.selector_size() - 20.0).abs() < 0.01);
        // ui dim = 18.0 * 0.85 = 15.3
        assert!((FONTS.ui.dim_size() - 15.3).abs() < 0.01);
        // hint bar key = 18.0 * 1.0 = 18.0
        assert!((FONTS.hint_bar.key_size() - 18.0).abs() < f32::EPSILON);
    }

    #[test]
    fn heading_sizes_decrease() {
        let h1 = FONTS.msg.bold.size(FONTS.msg.heading_h1);
        let h2 = FONTS.msg.bold.size(FONTS.msg.heading_h2);
        let h3 = FONTS.msg.bold.size(FONTS.msg.heading_h3);
        let body = FONTS.msg.body_size();
        assert!(h1 > h2, "H1 ({h1}) must be larger than H2 ({h2})");
        assert!(h2 > h3, "H2 ({h2}) must be larger than H3 ({h3})");
        assert!(h3 > body, "H3 ({h3}) must be larger than body ({body})");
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
