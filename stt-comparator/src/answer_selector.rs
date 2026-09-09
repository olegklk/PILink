// AnswerSelector — fullscreen mode for answering PI questions
// (Task 06; extension_ui_request dialogs, e.g. the ask_user_question tool).
//
// Rendering mirrors the original PI client's ask_user_question screen
// (see Screenshot_questions.png), adapted to the dark PI Link theme:
//   ❯ 1. React            ← bold label, cyan cursor on the selected row
//        Popular library  ← muted description line
//     2. Vue ...
//     N. Type something.  ← sentinel row for a free-form answer
//
// Data comes from a PendingDialog captured by PiRpcClient:
//   select  → option list (raw strings echoed verbatim in the response)
//   confirm → Yes / No rows
//   input / editor → straight to the custom-answer phase (voice + OSK)
//
// A sentinel row ("Type something." / localized) answers the select with the
// raw sentinel string; the extension then sends a follow-up `input` dialog
// which replaces the dialog in place (phase → Custom).

use crate::session::{DialogMethod, PendingDialog};
use crate::theme::{self, FONTS};
use crate::voice_input::VoiceInput;
use egui::{Color32, ScrollArea};

// ── Row model ───────────────────────────────────────────────────────────

/// One selectable row of the answer list.
#[derive(Clone, Debug)]
pub struct AnswerRow {
    /// Raw option string from the dialog — MUST be echoed verbatim in the
    /// response (the agent parses "N. Label — desc" and treats an out-of-list
    /// value as a dismissal).
    pub raw: String,
    /// 1-based display number.
    pub number: usize,
    /// Option label (parsed from "N. Label — desc").
    pub label: String,
    /// Optional description line.
    pub description: Option<String>,
    /// True for the trailing "Type something." sentinel row (free-form answer).
    pub is_custom: bool,
}

/// What the selector is showing.
#[derive(Clone, Debug, PartialEq)]
pub enum AnswerPhase {
    /// Option list (select / confirm).
    List,
    /// Free-form answer: voice input (Anbernic) or text field (Mac).
    Custom,
}

/// Fullscreen answer state. Owned by App while Mode::AnswerSelector is active.
pub struct AnswerState {
    /// The dialog being answered (id needed for the response frame).
    pub dialog: PendingDialog,
    /// Optional `[Header]` chip parsed from the title.
    pub header: Option<String>,
    /// Question text (title without the header chip / preview blocks).
    pub question: String,
    /// Parsed rows (options + sentinel, or Yes/No for confirm).
    pub rows: Vec<AnswerRow>,
    /// Cursor index into `rows`.
    pub cursor: usize,
    /// Current phase.
    pub phase: AnswerPhase,
    /// B pressed on a mandatory question — show the "choose an answer" warning.
    pub must_answer_warning: bool,
    /// Voice input for the custom answer (created lazily on Anbernic).
    pub voice_input: Option<VoiceInput>,
    /// Text fallback buffer (Mac) / prefilled text for editor dialogs.
    pub text_buffer: Option<String>,
}

// ── Parsing helpers ─────────────────────────────────────────────────────

/// Localized sentinel labels of the ask_user_question extension
/// ("Type something." row, see locales/*.json of rpiv-ask-user-question).
const SENTINEL_LABELS: &[&str] = &[
    "type something",
    "schreibe etwas",
    "escribe algo",
    "écrivez quelque chose",
    "digite algo",
    "escreva algo",
    "введите что-нибудь",
    "введіть щось",
    "输入内容",
];

fn is_sentinel_label(label: &str) -> bool {
    let norm = label
        .trim()
        .trim_end_matches(['.', '!', '。'])
        .trim()
        .to_lowercase();
    SENTINEL_LABELS.iter().any(|s| norm == *s)
}

/// Split a raw option string "N. Label — description" into parts.
/// The response must echo `raw` verbatim, so parsing is display-only.
fn parse_option_row(raw: &str, number: usize, is_last: bool) -> AnswerRow {
    let mut body = raw.trim();

    // Strip a leading "N. " / "N)" number prefix (all digits, then . or )).
    if let Some(dot) = body.find(['.', ')']) {
        let prefix = &body[..dot];
        if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
            body = body[dot + 1..].trim_start();
        }
    }

    // Split label / description on the first " — " (em dash with spaces,
    // exactly what the rpc-fallback formatOptionLine emits).
    let (label, description) = match body.find(" — ") {
        Some(pos) => {
            let desc_start = pos + " — ".len();
            (
                body[..pos].trim().to_string(),
                Some(body[desc_start..].trim().to_string()),
            )
        }
        None => (body.to_string(), None),
    };

    let is_custom = is_last && is_sentinel_label(&label);

    AnswerRow {
        raw: raw.to_string(),
        number,
        label,
        description,
        is_custom,
    }
}

/// Parse a dialog title into (optional `[Header]` chip, question text).
/// Preview blocks folded in by the rpc-fallback (`\n\n--- N. label preview ---`)
/// are stripped — the 640 px device screen has no room for them.
fn parse_title(title: &str) -> (Option<String>, String) {
    let mut rest = title.trim();

    // "[Header] question"
    let header = if rest.starts_with('[') {
        rest.find(']').and_then(|close| {
            if close <= 32 {
                let h = rest[1..close].trim().to_string();
                rest = rest[close + 1..].trim_start();
                if h.is_empty() { None } else { Some(h) }
            } else {
                None
            }
        })
    } else {
        None
    };

    // Strip preview blocks: everything from the first "\n\n--- " onwards.
    let question = match rest.find("\n\n--- ") {
        Some(pos) => rest[..pos].trim_end().to_string(),
        None => rest.to_string(),
    };

    (header, question)
}

impl AnswerState {
    /// Build the selector state from a pending dialog.
    pub fn new(dialog: PendingDialog) -> Self {
        let (header, question) = parse_title(&dialog.title);
        let mut st = Self {
            dialog,
            header,
            question,
            rows: Vec::new(),
            cursor: 0,
            phase: AnswerPhase::List,
            must_answer_warning: false,
            voice_input: None,
            text_buffer: None,
        };
        st.rebuild_rows();
        st
    }

    /// Replace the dialog in place (follow-up `input` after the sentinel row,
    /// or the next question of a multi-question form).
    pub fn replace_dialog(&mut self, dialog: PendingDialog) {
        let (header, question) = parse_title(&dialog.title);
        self.dialog = dialog;
        self.header = header;
        self.question = question;
        self.cursor = 0;
        self.must_answer_warning = false;
        self.rebuild_rows();
    }

    /// Rebuild rows for the current dialog method and pick the phase.
    fn rebuild_rows(&mut self) {
        self.rows.clear();
        match self.dialog.method {
            DialogMethod::Select => {
                let n = self.dialog.options.len();
                for (i, raw) in self.dialog.options.iter().enumerate() {
                    self.rows
                        .push(parse_option_row(raw, i + 1, i + 1 == n));
                }
                self.phase = if self.rows.is_empty() {
                    // No options at all — straight to the free-form answer.
                    self.enter_custom();
                    AnswerPhase::Custom
                } else {
                    AnswerPhase::List
                };
            }
            DialogMethod::Confirm => {
                self.rows.push(AnswerRow {
                    raw: "yes".into(),
                    number: 1,
                    label: "Yes".into(),
                    description: Some("Confirm".into()),
                    is_custom: false,
                });
                self.rows.push(AnswerRow {
                    raw: "no".into(),
                    number: 2,
                    label: "No".into(),
                    description: Some("Cancel".into()),
                    is_custom: false,
                });
                self.phase = AnswerPhase::List;
            }
            // Free-form dialogs go straight to the custom-answer phase.
            DialogMethod::Input | DialogMethod::Editor => {
                if self.text_buffer.is_none() {
                    self.text_buffer = self.dialog.prefill.clone();
                }
                self.enter_custom();
                self.phase = AnswerPhase::Custom;
            }
        }
    }

    /// Prepare the custom-answer phase: create the voice input (Anbernic)
    /// or fall back to the text buffer (Mac).
    pub fn enter_custom(&mut self) {
        self.phase = AnswerPhase::Custom;
        self.must_answer_warning = false;
        if self.voice_input.is_none() && crate::platform::current() == crate::platform::Platform::Anbernic
        {
            self.voice_input = Some(VoiceInput::new());
        }
    }

    /// Current custom-answer text (voice buffer, OSK-edited buffer or fallback).
    pub fn custom_text(&self) -> String {
        if let Some(ref vi) = self.voice_input {
            if !vi.text_buffer.is_empty() {
                return vi.text_buffer.clone();
            }
        }
        self.text_buffer.clone().unwrap_or_default()
    }

    /// Overwrite the custom-answer text (used when restoring from OSK edit).
    pub fn set_custom_text(&mut self, text: String) {
        if let Some(ref mut vi) = self.voice_input {
            vi.text_buffer = text.clone();
        }
        self.text_buffer = Some(text);
    }

    /// The row under the cursor.
    pub fn selected_row(&self) -> Option<&AnswerRow> {
        self.rows.get(self.cursor)
    }

    /// Stop the STT engine (called when leaving the mode).
    pub fn shutdown_voice(&mut self) {
        if let Some(mut vi) = self.voice_input.take() {
            vi.kill_server();
        }
    }

    // ── rendering ───────────────────────────────────────────────────────

    /// Draw the question block (header chip + question text).
    fn draw_question(&self, ui: &mut egui::Ui) {
        if let Some(ref header) = self.header {
            ui.label(
                egui::RichText::new(format!("[{}]", header))
                    .color(theme::DIM)
                    .size(FONTS.ui.dim_size())
                    .strong(),
            );
            ui.add_space(2.0);
        }
        ui.label(
            egui::RichText::new(&self.question)
                .color(theme::ACCENT_YELLOW)
                .size(FONTS.msg.bold.size(FONTS.msg.assistant))
                .strong(),
        );
    }

    /// Draw the option list (PI-client style: ❯ cursor, bold label, muted desc).
    fn draw_rows(&mut self, ui: &mut egui::Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            for (i, row) in self.rows.iter().enumerate() {
                let selected = i == self.cursor;
                let cursor_glyph = if selected { "❯" } else { " " };
                let num_color = if selected { theme::ACCENT } else { theme::MUTED };

                // Line 1: ❯ N. Label
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(cursor_glyph)
                            .color(theme::ACCENT)
                            .size(FONTS.msg.regular.size(FONTS.msg.assistant))
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("{}.", row.number))
                            .color(num_color)
                            .size(FONTS.msg.bold.size(FONTS.msg.assistant))
                            .strong(),
                    );
                    ui.add_space(6.0);
                    let label_color = if row.is_custom {
                        theme::ACCENT_PURPLE
                    } else {
                        theme::WHITE
                    };
                    ui.label(
                        egui::RichText::new(&row.label)
                            .color(label_color)
                            .size(FONTS.msg.bold.size(FONTS.msg.assistant))
                            .strong(),
                    );
                });

                // Line 2: description (indented under the label column).
                if let Some(ref desc) = row.description {
                    ui.label(
                        egui::RichText::new(format!("      {}", desc))
                            .color(theme::MUTED)
                            .size(FONTS.msg.regular.size(FONTS.msg.assistant)),
                    );
                }
                ui.add_space(6.0);
            }
        });
    }

    /// Draw the custom-answer phase: voice input (Anbernic) or text field (Mac).
    fn draw_custom(&mut self, ui: &mut egui::Ui) {
        if let Some(ref mut vi) = self.voice_input {
            vi.update_engine();
            vi.draw(ui);
        } else {
            // Mac text fallback.
            let mut buf = self.text_buffer.take().unwrap_or_default();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(&mut buf)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Body)
                        .hint_text("Type your answer…"),
                );
                response.request_focus();
            });
            self.text_buffer = Some(buf);
        }
    }

    /// Draw the main content for the current phase (inside the panel, below
    /// the question block).
    pub fn draw_content(&mut self, ui: &mut egui::Ui) {
        match self.phase {
            AnswerPhase::List => self.draw_rows(ui),
            AnswerPhase::Custom => self.draw_custom(ui),
        }
    }

    /// Draw the question block publicly (used by the app wrapper).
    pub fn draw_question_block(&self, ui: &mut egui::Ui) {
        self.draw_question(ui);
        ui.add_space(10.0);
    }

    /// Hint-bar buttons for the current phase.
    pub fn hint_buttons(&self) -> Vec<crate::hint_bar::HintButton> {
        use crate::hint_bar::HintButton;
        match self.phase {
            AnswerPhase::List => vec![
                HintButton::new("↑↓", "Navigate"),
                HintButton::new("A", "Select"),
                HintButton::new("B", "Answer!"),
            ],
            AnswerPhase::Custom => {
                if self.voice_input.is_some() {
                    vec![
                        HintButton::new("A", "Rec"),
                        HintButton::new("Y", "Menu"),
                        HintButton::new("B", "Answer!"),
                    ]
                } else {
                    vec![
                        HintButton::new("Tab", "Menu"),
                        HintButton::new("Esc", "Answer!"),
                    ]
                }
            }
        }
    }
}

/// True if the dialog id is a valid UUID-ish string (defensive — never send a
/// response frame without an id).
pub fn has_valid_id(dialog: &PendingDialog) -> bool {
    !dialog.id.is_empty()
}

/// Small helper for warning overlay drawing (kept public for app.rs).
pub fn warning_bg() -> Color32 {
    theme::PANEL_BG
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(method: DialogMethod, title: &str, options: Vec<String>) -> PendingDialog {
        PendingDialog {
            id: "test-id".into(),
            method,
            title: title.into(),
            message: None,
            options,
            placeholder: None,
            prefill: None,
        }
    }

    #[test]
    fn parse_option_row_label_and_description() {
        let row = parse_option_row("1. React — Популярная библиотека от Meta", 1, false);
        assert_eq!(row.label, "React");
        assert_eq!(row.description.as_deref(), Some("Популярная библиотека от Meta"));
        assert!(!row.is_custom);
        // Raw string must survive verbatim for the response echo.
        assert_eq!(row.raw, "1. React — Популярная библиотека от Meta");
    }

    #[test]
    fn parse_option_row_number_prefix_variants() {
        let row = parse_option_row("12) Vue — Прогрессивный фреймворк", 12, false);
        assert_eq!(row.label, "Vue");
        assert_eq!(row.number, 12);

        // No number prefix at all (plain extension select dialog).
        let row = parse_option_row("Allow", 1, false);
        assert_eq!(row.label, "Allow");
        assert!(row.description.is_none());
    }

    #[test]
    fn parse_option_row_em_dash_only_in_description() {
        // Only the FIRST " — " splits label/description.
        let row = parse_option_row("3. A — B — C", 3, false);
        assert_eq!(row.label, "A");
        assert_eq!(row.description.as_deref(), Some("B — C"));
    }

    #[test]
    fn sentinel_detection_en_and_ru() {
        let opts = vec![
            "1. React — lib".to_string(),
            "2. Vue — framework".to_string(),
            "3. Type something.".to_string(),
        ];
        let st = AnswerState::new(make(DialogMethod::Select, "Pick one?", opts));
        assert_eq!(st.rows.len(), 3);
        assert!(!st.rows[0].is_custom);
        assert!(!st.rows[1].is_custom);
        assert!(st.rows[2].is_custom);

        let opts_ru = vec!["1. Да".to_string(), "2. Введите что-нибудь.".to_string()];
        let st = AnswerState::new(make(DialogMethod::Select, "q", opts_ru));
        assert!(st.rows[1].is_custom);
    }

    #[test]
    fn sentinel_must_be_last_row() {
        // A "Type something." label in the middle is a plain option.
        let opts = vec![
            "1. Type something. — custom tool".to_string(),
            "2. Vue".to_string(),
        ];
        let st = AnswerState::new(make(DialogMethod::Select, "q", opts));
        assert!(!st.rows[0].is_custom);
    }

    #[test]
    fn title_header_and_preview_stripping() {
        let (header, question) = parse_title("[Auth method] Какой фреймворк вы хотите использовать?");
        assert_eq!(header.as_deref(), Some("Auth method"));
        assert_eq!(question, "Какой фреймворк вы хотите использовать?");

        let (header, question) = parse_title("Какой фреймворк?\n\n--- 1. React preview ---\n<div/>");
        assert!(header.is_none());
        assert_eq!(question, "Какой фреймворк?");
    }

    #[test]
    fn select_state_defaults() {
        let st = AnswerState::new(make(
            DialogMethod::Select,
            "Question?",
            vec!["1. A — a".into(), "2. Type something.".into()],
        ));
        assert_eq!(st.phase, AnswerPhase::List);
        assert_eq!(st.cursor, 0);
        assert_eq!(st.rows.len(), 2);
    }

    #[test]
    fn input_goes_straight_to_custom() {
        let st = AnswerState::new(make(DialogMethod::Input, "Type your answer:", vec![]));
        assert_eq!(st.phase, AnswerPhase::Custom);
        assert!(st.rows.is_empty());
        assert_eq!(st.custom_text(), "");
    }

    #[test]
    fn editor_prefill_becomes_text() {
        let mut d = make(DialogMethod::Editor, "Edit text", vec![]);
        d.prefill = Some("Line 1\nLine 2".into());
        let st = AnswerState::new(d);
        assert_eq!(st.phase, AnswerPhase::Custom);
        assert_eq!(st.custom_text(), "Line 1\nLine 2");
    }

    #[test]
    fn confirm_rows_are_yes_no() {
        let st = AnswerState::new(make(DialogMethod::Confirm, "Clear session?", vec![]));
        assert_eq!(st.rows.len(), 2);
        assert_eq!(st.rows[0].label, "Yes");
        assert_eq!(st.rows[1].label, "No");
    }

    #[test]
    fn replace_dialog_switches_to_input_phase() {
        let mut st = AnswerState::new(make(
            DialogMethod::Select,
            "Q?",
            vec!["1. A — a".into(), "2. Type something.".into()],
        ));
        assert_eq!(st.phase, AnswerPhase::List);

        st.replace_dialog(make(DialogMethod::Input, "Type your answer:", vec![]));
        assert_eq!(st.phase, AnswerPhase::Custom);
        assert_eq!(st.dialog.id, "test-id");
    }
}
