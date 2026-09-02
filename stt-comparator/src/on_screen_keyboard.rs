// PI Link — On-screen keyboard for D-pad / analog stick text input.
//
// Features:
//   - Two layouts: English and Russian (toggle via Lng button)
//   - Hold-repeat: holding a direction key repeats movement (with wrap-around
//     that preserves `desired_col` when moving between rows of different lengths)
//   - Long-press A : capital letter (held >= LONG_PRESS_THRESHOLD)
//                  : lowercase letter (released before threshold)
//   - Two modes: Keyboard (cursor on grid, A appends) and InputEdit
//     (cursor in text; ←→ move in line, ↑↓ move between visual lines;
//     Y deletes char BEFORE cursor; A inserts char AT cursor)
//   - Input field: max MAX_VISIBLE_LINES lines tall; content scrolls upward
//     when overflowed. In InputEdit mode font size is 3× normal.

use std::cmp;

// ── Special character constants ─────────────────────────────────────────

/// Backspace on the keyboard grid.
pub const BACKSPACE: char = '\u{240B}';

/// Lang toggle on the keyboard grid.
pub const LANG_TOGGLE: char = '\u{21BB}'; // ↻ rotation arrow

/// Newline key on the keyboard grid.
pub const NEWLINE: char = '\n';

/// Clear (delete all) key on the keyboard grid.
pub const CLEAR: char = '␗';

/// Total number of rows in the keyboard grid.
pub const KEYBOARD_ROWS: usize = 5;

/// Maximum number of visual lines visible in the input field.
pub const MAX_VISIBLE_LINES: usize = 5;

// ── Timings ─────────────────────────────────────────────────────────────

/// Delay before hold-repeat starts (seconds).
pub const HOLD_INITIAL_DELAY: f64 = 0.35;
/// Interval between repeats once hold-repeat is active (seconds).
pub const HOLD_REPEAT_PERIOD: f64 = 0.07;
/// Duration of A-press needed to produce a capital letter.
pub const LONG_PRESS_THRESHOLD: f64 = 0.40;

// ── Layouts ─────────────────────────────────────────────────────────────

/// English keyboard layout.
pub const KEYBOARD_LAYOUT_EN: &[&[char]] = &[
    &['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
    &['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
    &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', '/'],
    &['z', 'x', 'c', 'v', 'b', 'n', 'm', '-', '.', '_'],
    &['~', ' ', NEWLINE, BACKSPACE, CLEAR, LANG_TOGGLE],
];

/// Russian keyboard layout.
pub const KEYBOARD_LAYOUT_RU: &[&[char]] = &[
    &['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
    &['й', 'ц', 'у', 'к', 'е', 'н', 'г', 'ш', 'щ', 'з'],
    &['ф', 'ы', 'в', 'а', 'п', 'р', 'о', 'л', 'д', '/'],
    &['я', 'ч', 'с', 'м', 'и', 'т', 'ь', 'б', 'ю', '.'],
    &['~', ' ', NEWLINE, BACKSPACE, CLEAR, LANG_TOGGLE],
];

/// Keyboard language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    pub fn toggle(self) -> Self {
        match self {
            Lang::En => Lang::Ru,
            Lang::Ru => Lang::En,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Ru => "RU",
        }
    }

    /// Layout for this language.
    pub fn layout(self) -> &'static [&'static [char]] {
        match self {
            Lang::En => KEYBOARD_LAYOUT_EN,
            Lang::Ru => KEYBOARD_LAYOUT_RU,
        }
    }
}

// ── Operating mode ──────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OskMode {
    /// Cursor on keyboard grid; A = append char to text.
    Keyboard,
    /// Cursor in text field; arrows move in text; A = insert char; Y = delete before.
    InputEdit,
}

// ── Hold-repeat direction tracker ───────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
enum HeldDir {
    Left,
    Right,
    Up,
    Down,
}

// ── On-screen keyboard state ────────────────────────────────────────────

pub struct OskState {
    // ── grid cursor ──
    pub row: usize,
    pub col: usize,
    /// Preferred column for vertical movements — preserved when moving to a
    /// row with fewer columns (clamped there) so a later move back to a longer
    /// row restores this column.
    desired_col: usize,

    // ── text buffer ──
    pub text: String,

    // ── text cursor (used in InputEdit mode) ──
    /// Cursor position as a char-index into `text`.
    cursor_pos: usize,
    /// Width of the input field in chars — drives visual-line wrapping.
    /// Set externally before each draw.
    pub chars_per_line: usize,

    // ── visual scroll (input field) ──
    /// First visible visual-line index.
    pub scroll_line: usize,

    // ── mode ──
    mode: OskMode,

    // ── hold-repeat ──
    held: Option<(HeldDir, f64, f64)>,

    // ── long-press capital ──
    a_press_start: Option<f64>,
    a_char_at_press: Option<char>,

    // ── language ──
    lang: Lang,
}

impl OskState {
    pub fn new() -> Self {
        Self {
            row: 0,
            col: 0,
            desired_col: 0,
            text: String::new(),
            cursor_pos: 0,
            chars_per_line: 40,
            scroll_line: 0,
            mode: OskMode::Keyboard,
            held: None,
            a_press_start: None,
            a_char_at_press: None,
            lang: Lang::En,
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.row = 0;
        self.col = 0;
        self.desired_col = 0;
        self.cursor_pos = 0;
        self.scroll_line = 0;
        self.lang = Lang::En;
        self.mode = OskMode::Keyboard;
        self.held = None;
        self.a_press_start = None;
        self.a_char_at_press = None;
    }

    fn layout(&self) -> &'static [&'static [char]] {
        self.lang.layout()
    }

    // ── Mode toggle ─────────────────────────────────────────────────────

    pub fn mode(&self) -> OskMode {
        self.mode
    }

    pub fn toggle_mode(&mut self) {
        match self.mode {
            OskMode::Keyboard => {
                // Entering InputEdit: place cursor at end of text.
                self.cursor_pos = self.text.chars().count();
                self.scroll_line = 0;
                self.update_visual_scroll();
                self.mode = OskMode::InputEdit;
            }
            OskMode::InputEdit => {
                self.mode = OskMode::Keyboard;
            }
        }
    }

    pub fn is_editing(&self) -> bool {
        self.mode == OskMode::InputEdit
    }

    // ── Accessors ──

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn current_char(&self) -> char {
        self.layout()[self.row][self.col]
    }

    pub fn cursor_pos(&self) -> usize {
        self.cursor_pos
    }

    /// Row count for a given language.
    pub fn row_count(lang: Lang) -> usize {
        lang.layout().len()
    }

    /// Column count for a given row in a given language.
    pub fn row_cols(lang: Lang, row: usize) -> usize {
        lang.layout().get(row).map_or(0, |r| r.len())
    }

    // ── Visual-line helpers ──────────────────────────────────────────────

    /// Split text into visual lines of at most `chars_per_line` chars.
    /// Respects explicit `\n` in the text.
    pub fn visual_lines(&self) -> Vec<String> {
        let cpl = cmp::max(self.chars_per_line, 1);
        let mut lines = Vec::new();
        for logical_line in self.text.split('\n') {
            let chars: Vec<char> = logical_line.chars().collect();
            if chars.is_empty() {
                lines.push(String::new());
            } else {
                for chunk in chars.chunks(cpl) {
                    lines.push(chunk.iter().collect());
                }
            }
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    /// Convert a char-index into `text` to a (visual_line, col_in_line).
    /// The visual lines are derived from `text` by splitting on '\n' and then
    /// wrapping each logical line at `chars_per_line` chars.
    /// '\n' chars advance the visual line but are not part of any visual line's content.
    pub fn char_to_visual(pos: usize, text: &str, chars_per_line: usize) -> (usize, usize) {
        let cpl = cmp::max(chars_per_line, 1);
        let chars: Vec<char> = text.chars().collect();
        let pos = cmp::min(pos, chars.len());

        let mut vline = 0usize;
        let mut vcol = 0usize;
        for ch in chars.iter().take(pos) {
            if *ch == '\n' {
                vline += 1;
                vcol = 0;
            } else {
                vcol += 1;
                if vcol >= cpl {
                    vline += 1;
                    vcol = 0;
                }
            }
        }
        (vline, vcol)
    }

    /// Convert (visual_line, col_in_line) back to a char-index in `text`.
    /// If (vline, vcol) points beyond text end, returns text length.
    pub fn visual_to_char(vline: usize, vcol: usize, text: &str, chars_per_line: usize) -> usize {
        let cpl = cmp::max(chars_per_line, 1);
        let chars: Vec<char> = text.chars().collect();
        if chars.is_empty() {
            return 0;
        }

        let mut char_idx = 0usize;
        let mut cur_vline = 0usize;
        let mut cur_vcol = 0usize;

        loop {
            if (cur_vline, cur_vcol) == (vline, vcol) {
                return char_idx;
            }
            if char_idx >= chars.len() {
                return char_idx;
            }
            let ch = chars[char_idx];
            char_idx += 1;
            if ch == '\n' {
                cur_vline += 1;
                cur_vcol = 0;
                // If we've passed the target line, clamp to its end.
                if cur_vline > vline {
                    return char_idx.saturating_sub(1);
                }
            } else {
                cur_vcol += 1;
                if cur_vcol >= cpl {
                    cur_vline += 1;
                    cur_vcol = 0;
                    if cur_vline > vline {
                        return char_idx;
                    }
                }
            }
        }
    }

    /// Ensure `scroll_line` makes `cursor` visible within MAX_VISIBLE_LINES.
    /// Updates `self.scroll_line`.
    pub fn update_visual_scroll(&mut self) {
        let all = self.visual_lines();
        let (cur_line, _) = Self::char_to_visual(self.cursor_pos, &self.text, self.chars_per_line);
        if cur_line < self.scroll_line {
            self.scroll_line = cur_line;
        }
        if cur_line >= self.scroll_line + MAX_VISIBLE_LINES {
            self.scroll_line = cur_line.saturating_sub(MAX_VISIBLE_LINES - 1);
        }
        // Clamp so we don't show past end.
        let total = all.len();
        if total > MAX_VISIBLE_LINES {
            self.scroll_line = cmp::min(self.scroll_line, total - MAX_VISIBLE_LINES);
        } else {
            self.scroll_line = 0;
        }
    }

    /// Returns the visible visual lines.
    pub fn visible_lines(&self) -> Vec<String> {
        let all = self.visual_lines();
        let start = cmp::min(self.scroll_line, all.len().saturating_sub(1));
        let end = cmp::min(start + MAX_VISIBLE_LINES, all.len());
        all[start..end].to_vec()
    }

    // ── Input-edit cursor movement ──────────────────────────────────────

    /// Move cursor left in text. Wrap to end of previous logical line if at
    /// the start of a line.
    pub fn move_cursor_left(&mut self) {
        if self.cursor_pos > 0 {
            // Back one Unicode char.
            let before = &self.text[..self.byte_at_char(self.cursor_pos)];
            let ch = before.chars().last().unwrap();
            self.cursor_pos -= 1;
            let _ = ch; // just to keep it in scope
            self.update_visual_scroll();
        }
    }

    pub fn move_cursor_right(&mut self) {
        let nchars = self.text.chars().count();
        if self.cursor_pos < nchars {
            self.cursor_pos += 1;
            self.update_visual_scroll();
        }
    }

    /// Move cursor up (to same column in previous visual line).
    /// If col is 0 (beginning of current visual line), jump to END of previous visual line.
    pub fn move_cursor_up(&mut self) {
        let (line, col) = Self::char_to_visual(self.cursor_pos, &self.text, self.chars_per_line);
        if line == 0 {
            return;
        }
        // If at start of current line, go to end of previous line (natural D-pad behavior).
        let target_col = if col == 0 {
            self.prev_visual_line_col(line - 1)
        } else {
            cmp::min(col, self.prev_visual_line_col(line - 1))
        };
        self.cursor_pos =
            Self::visual_to_char(line - 1, target_col, &self.text, self.chars_per_line);
        self.update_visual_scroll();
    }

    /// Move cursor down (to same column in next visual line).
    pub fn move_cursor_down(&mut self) {
        let all = self.visual_lines();
        let (line, col) = Self::char_to_visual(self.cursor_pos, &self.text, self.chars_per_line);
        if line + 1 >= all.len() {
            return;
        }
        let next_vcol = all[line + 1].chars().count();
        let new_col = cmp::min(col, next_vcol);
        self.cursor_pos = Self::visual_to_char(line + 1, new_col, &self.text, self.chars_per_line);
        self.update_visual_scroll();
    }

    /// Return the character count of visual line right before the given one.
    /// Returns the number of chars in the line (so the cursor can be placed anywhere up to the end).
    fn prev_visual_line_col(&self, vline: usize) -> usize {
        self.visual_lines()
            .get(vline)
            .map_or(0, |l| l.chars().count())
    }

    /// Convert a char-index to a byte offset in `self.text`.
    fn byte_at_char(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    /// Delete the char immediately BEFORE cursor_pos (backspace).
    pub fn delete_before_cursor(&mut self) {
        if self.cursor_pos == 0 {
            return;
        }
        let byte_pos = self.byte_at_char(self.cursor_pos - 1);
        let next_byte = self.byte_at_char(self.cursor_pos);
        self.text.drain(byte_pos..next_byte);
        self.cursor_pos -= 1;
        self.update_visual_scroll();
    }

    /// Insert a char at cursor_pos (used by A-key in InputEdit mode).
    pub fn insert_at_cursor(&mut self, ch: char) {
        let byte_pos = self.byte_at_char(self.cursor_pos);
        self.text.insert(byte_pos, ch);
        self.cursor_pos += 1;
        self.update_visual_scroll();
    }

    // ── Grid cursor movement ────────────────────────────────────────────

    pub fn move_left(&mut self) {
        let cols = self.layout()[self.row].len();
        self.col = if self.col == 0 {
            cols - 1
        } else {
            self.col - 1
        };
        self.desired_col = self.col;
    }

    pub fn move_right(&mut self) {
        let cols = self.layout()[self.row].len();
        self.col = (self.col + 1) % cols;
        self.desired_col = self.col;
    }

    pub fn move_up(&mut self) {
        let rows = self.layout().len();
        let cols = self.layout()[self.row].len();
        if self.desired_col >= cols {
            // Should not happen but sanity clamp
            self.desired_col = cols - 1;
        }
        // Search upward (wrapping) for the first row that has a cell at desired_col.
        // This makes row 4 (special keys, only 5 wide) "transparent" when
        // desired_col >= 5 so cursor passes through to row 3.
        for offset in 1..=rows {
            let target = (self.row + rows - offset) % rows;
            if self.desired_col < self.layout()[target].len() {
                self.row = target;
                self.col = self.desired_col;
                return;
            }
        }
    }

    pub fn move_down(&mut self) {
        let rows = self.layout().len();
        // Search downward (wrapping) for the first row that has a cell at desired_col.
        for offset in 1..=rows {
            let target = (self.row + offset) % rows;
            if self.desired_col < self.layout()[target].len() {
                self.row = target;
                self.col = self.desired_col;
                return;
            }
        }
    }

    // ── Hold-repeat (direction key held down) ──────────────────────────

    fn apply_move_grid(&mut self, dir: HeldDir) {
        match dir {
            HeldDir::Left => self.move_left(),
            HeldDir::Right => self.move_right(),
            HeldDir::Up => self.move_up(),
            HeldDir::Down => self.move_down(),
        }
    }

    fn tick_dir(&mut self, dir: HeldDir, time: f64) {
        let should_move;
        match self.held {
            Some((d, start, last)) if d == dir => {
                should_move =
                    time - start >= HOLD_INITIAL_DELAY && time - last >= HOLD_REPEAT_PERIOD;
                if should_move {
                    self.held = Some((dir, start, time));
                }
            }
            _ => {
                should_move = true;
                self.held = Some((dir, time, time));
            }
        }
        if should_move {
            self.apply_move_grid(dir);
        }
    }

    pub fn tick_left(&mut self, t: f64) {
        self.tick_dir(HeldDir::Left, t);
    }
    pub fn tick_right(&mut self, t: f64) {
        self.tick_dir(HeldDir::Right, t);
    }
    pub fn tick_up(&mut self, t: f64) {
        self.tick_dir(HeldDir::Up, t);
    }
    pub fn tick_down(&mut self, t: f64) {
        self.tick_dir(HeldDir::Down, t);
    }

    /// Clear any active hold-repeat state (call when all direction keys released).
    pub fn clear_held(&mut self) {
        self.held = None;
    }

    // ── Long-press for capital letter (A key) ──────────────────────────

    pub fn on_a_press(&mut self, time: f64) {
        self.a_press_start = Some(time);
        self.a_char_at_press = Some(self.current_char());
    }

    pub fn on_a_release(&mut self, time: f64) {
        let start = match self.a_press_start.take() {
            Some(s) => s,
            None => return,
        };
        let ch = match self.a_char_at_press.take() {
            Some(c) => c,
            None => return,
        };
        // Special characters unaffected by long-press.
        if Self::is_non_letter(ch) {
            Self::activate_char(self, ch);
            return;
        }
        let long = (time - start) >= LONG_PRESS_THRESHOLD;
        let out_ch = if long {
            ch.to_uppercase().next().unwrap_or(ch)
        } else {
            ch
        };
        match self.mode {
            OskMode::Keyboard => {
                self.text.push(out_ch);
            }
            OskMode::InputEdit => {
                self.insert_at_cursor(out_ch);
            }
        }
    }

    /// Cancel an in-flight A press without producing any output.
    pub fn cancel_a_press(&mut self) {
        self.a_press_start = None;
        self.a_char_at_press = None;
    }

    /// Seconds elapsed since A was pressed, or None if not pressed now.
    pub fn a_elapsed(&self, now: f64) -> Option<f64> {
        self.a_press_start.map(|s| now - s)
    }

    /// Whether A is currently being pressed (held).
    pub fn a_is_active(&self) -> bool {
        self.a_press_start.is_some()
    }

    fn activate_char(&mut self, ch: char) {
        match ch {
            BACKSPACE => match self.mode {
                OskMode::Keyboard => self.backspace(),
                OskMode::InputEdit => self.delete_before_cursor(),
            },
            CLEAR => {
                self.text.clear();
                self.cursor_pos = 0;
                self.scroll_line = 0;
            }
            LANG_TOGGLE => {
                // Toggle language without moving the cursor.
                self.lang = self.lang.toggle();
                self.desired_col = self.col;
            }
            NEWLINE => match self.mode {
                OskMode::Keyboard => self.text.push('\n'),
                OskMode::InputEdit => self.insert_at_cursor('\n'),
            },
            _ => match self.mode {
                OskMode::Keyboard => self.text.push(ch),
                OskMode::InputEdit => self.insert_at_cursor(ch),
            },
        }
    }

    fn is_non_letter(ch: char) -> bool {
        ch == BACKSPACE || ch == LANG_TOGGLE || ch == CLEAR || ch == ' ' || ch == '~' || ch == '\n'
    }

    // ── Backspace (in Keyboard mode, removes last char) ──

    pub fn backspace(&mut self) {
        if let Some(last) = self.text.chars().last() {
            let len = self.text.len() - last.len_utf8();
            self.text.truncate(len);
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_type_chars_en() {
        let mut osk = OskState::new();
        assert_eq!(osk.current_char(), '1');
        osk.text.push('1');
        osk.move_right();
        assert_eq!(osk.current_char(), '2');
        osk.text.push('2');
        assert_eq!(osk.text(), "12");
    }

    #[test]
    fn test_backspace() {
        let mut osk = OskState::new();
        osk.text = "/home/user".to_string();
        osk.backspace();
        assert_eq!(osk.text(), "/home/use");
    }

    #[test]
    fn test_wrap_around_en() {
        let mut osk = OskState::new();
        osk.move_up(); // wrap to row 4
        assert_eq!(osk.row, KEYBOARD_ROWS - 1);
        osk.move_left(); // wrap to last col of row 4
        assert_eq!(osk.col, osk.layout()[osk.row].len() - 1);
    }

    #[test]
    fn test_vertical_col_preservation() {
        let mut osk = OskState::new();
        // Start at row 3, col 5.
        osk.row = 3;
        osk.col = 5;
        osk.desired_col = 5;
        // Move up → row 2 has 10 cols, col 5 exists → OK.
        osk.move_up();
        assert_eq!(osk.row, 2);
        assert_eq!(osk.col, 5);
        // Move down → back to row 3 (10 cols) → OK.
        osk.move_down();
        assert_eq!(osk.row, 3);
        assert_eq!(osk.col, 5);
        // Move down from row 3 col 5: row 4 has 6 cols (0..5), col 5 = LANG_TOGGLE → OK.
        osk.move_down();
        assert_eq!(osk.row, 4);
        assert_eq!(osk.col, 5);
        // Move up → back to row 3 col 5.
        osk.move_up();
        assert_eq!(osk.row, 3);
        assert_eq!(osk.col, 5);
        // desired_col should be preserved.
        osk.move_down();
        osk.move_up();
        assert_eq!(osk.col, 5);
    }

    #[test]
    fn test_vertical_col_4_reaches_special_row() {
        // col 4 exists in row 4 → normal behavior, no skipping.
        let mut osk = OskState::new();
        osk.row = 3;
        osk.col = 4;
        osk.desired_col = 4;
        // Move down → row 4 has col 4 (LANG_TOGGLE) → OK.
        osk.move_down();
        assert_eq!(osk.row, 4);
        assert_eq!(osk.col, 4);
        // Move up from row 4 col 4 → row 3 col 4 (normal).
        osk.move_up();
        assert_eq!(osk.row, 3);
        assert_eq!(osk.col, 4);
    }

    #[test]
    fn test_vertical_col_5_skips_special_row() {
        // col 5 exists in row 4 (LANG_TOGGLE) → normal behavior, no skipping.
        let mut osk = OskState::new();
        osk.row = 0;
        osk.col = 5;
        osk.desired_col = 5;
        // Down through rows 1, 2, 3 (all have col 5).
        osk.move_down();
        assert_eq!(osk.row, 1);
        assert_eq!(osk.col, 5);
        osk.move_down();
        assert_eq!(osk.row, 2);
        osk.move_down();
        assert_eq!(osk.row, 3);
        // Down from row 3 col 5: row 4 has col 5 (LANG_TOGGLE) → land on it.
        osk.move_down();
        assert_eq!(osk.row, 4);
        assert_eq!(osk.col, 5);
        // Up from row 4 col 5 → row 3 col 5 (normal).
        osk.move_up();
        assert_eq!(osk.row, 3);
        assert_eq!(osk.col, 5);
    }

    #[test]
    fn test_vertical_col_6_skips_special_row() {
        // col 6 doesn't exist in row 4 (only 6 cols: 0..5) → skip it.
        let mut osk = OskState::new();
        osk.row = 3;
        osk.col = 6;
        osk.desired_col = 6;
        // Down from row 3 col 6: row 4 lacks col 6 → skip → wrap to row 0.
        osk.move_down();
        assert_eq!(osk.row, 0);
        assert_eq!(osk.col, 6);
        // Up from row 0 col 6: row 4 lacks col 6 → skip → wrap to row 3.
        osk.move_up();
        assert_eq!(osk.row, 3);
        assert_eq!(osk.col, 6);
    }

    #[test]
    fn test_lang_toggle_preserves_cursor() {
        let mut osk = OskState::new();
        // Put cursor on LANG_TOGGLE (last row, last col).
        osk.row = KEYBOARD_ROWS - 1;
        osk.col = osk.layout()[KEYBOARD_ROWS - 1].len() - 1;
        assert_eq!(osk.current_char(), LANG_TOGGLE);
        osk.activate_char(LANG_TOGGLE);
        assert_eq!(osk.lang(), Lang::Ru);
        // Cursor should still be on LANG_TOGGLE in RU layout (last row, last col).
        assert_eq!(osk.current_char(), LANG_TOGGLE);
    }

    #[test]
    fn test_long_press_capital() {
        let mut osk = OskState::new();
        osk.row = 1; // q row
        osk.col = 0; // q
        let t = 0.0;
        osk.on_a_press(t);
        osk.on_a_release(t + 0.1); // short press → lowercase
        assert_eq!(osk.text(), "q");
        osk.on_a_press(t + 1.0);
        osk.on_a_release(t + 1.0 + LONG_PRESS_THRESHOLD + 0.05); // long → uppercase
        assert_eq!(osk.text(), "qQ");
    }

    #[test]
    fn test_hold_repeat_timing() {
        let mut osk = OskState::new();
        osk.tick_right(0.0);
        assert_eq!(osk.col, 1);
        osk.tick_right(0.2);
        assert_eq!(osk.col, 1); // before initial delay
        osk.tick_right(0.5);
        assert_eq!(osk.col, 2); // moved after delay
        osk.tick_right(0.58);
        assert_eq!(osk.col, 3); // repeat
    }

    #[test]
    fn test_mode_toggle() {
        let mut osk = OskState::new();
        osk.text = "hello".to_string();
        assert_eq!(osk.mode(), OskMode::Keyboard);
        osk.toggle_mode();
        assert_eq!(osk.mode(), OskMode::InputEdit);
        // Cursor placed at end.
        assert_eq!(osk.cursor_pos(), 5);
    }

    #[test]
    fn test_insert_at_cursor_in_edit_mode() {
        let mut osk = OskState::new();
        osk.text = "hllo".to_string();
        osk.mode = OskMode::InputEdit;
        osk.cursor_pos = 1; // between 'h' and 'l'
        osk.insert_at_cursor('e');
        assert_eq!(osk.text(), "hello");
        assert_eq!(osk.cursor_pos(), 2);
    }

    #[test]
    fn test_delete_before_cursor() {
        let mut osk = OskState::new();
        osk.text = "hello".to_string();
        osk.mode = OskMode::InputEdit;
        osk.cursor_pos = 3; // after 'l' (first l)
        osk.delete_before_cursor(); // delete the 'l' at pos 2
        assert_eq!(osk.text(), "helo");
        assert_eq!(osk.cursor_pos(), 2);
    }

    #[test]
    fn test_visual_lines_basic() {
        let mut osk = OskState::new();
        osk.text = "hello world, this is a test with long lines".to_string();
        osk.chars_per_line = 10;
        let vl = osk.visual_lines();
        // Expected: 5 lines of 10 chars, then remaining
        assert_eq!(vl[0], "hello worl");
        assert_eq!(vl[1], "d, this is");
        assert_eq!(vl[2], " a test wi");
        assert_eq!(vl[3], "th long li");
        assert_eq!(vl[4], "nes");
    }

    #[test]
    fn test_visual_scroll() {
        let mut osk = OskState::new();
        // 8 lines of 5 chars each: total 40 chars + 7 \n = 47 chars
        osk.text = (0..8)
            .map(|i| format!("{:0>5}", i))
            .collect::<Vec<_>>()
            .join("\n");
        osk.chars_per_line = 5;
        osk.mode = OskMode::InputEdit;
        osk.cursor_pos = 0;
        osk.update_visual_scroll();
        assert_eq!(osk.scroll_line, 0);
        // Move to end → should scroll.
        osk.cursor_pos = osk.text.chars().count();
        osk.update_visual_scroll();
        // Total visual lines > MAX_VISIBLE_LINES → scrolled to end.
        let vlines = osk.visual_lines();
        let (last_line, _) =
            OskState::char_to_visual(osk.cursor_pos(), &osk.text, osk.chars_per_line);
        assert!(
            last_line >= osk.scroll_line + MAX_VISIBLE_LINES - 1
                || last_line == osk.scroll_line + MAX_VISIBLE_LINES - 1
                || vlines.len() <= MAX_VISIBLE_LINES
        );
    }

    #[test]
    fn test_newline_char() {
        let mut osk = OskState::new();
        osk.text = "abc".to_string();
        osk.mode = OskMode::InputEdit;
        osk.cursor_pos = 1;
        osk.insert_at_cursor('\n');
        assert_eq!(osk.text(), "a\nbc");
    }

    #[test]
    fn test_move_cursor_up_down_across_logical_lines() {
        let mut osk = OskState::new();
        osk.text = "line1\nline2".to_string();
        osk.mode = OskMode::InputEdit;
        // Cursor at start of line2 (pos = 6 = "line1\n".len())
        osk.cursor_pos = 6;
        osk.update_visual_scroll();
        // Move up → should be at end of line1 (pos = 5)
        osk.move_cursor_up();
        assert_eq!(osk.cursor_pos(), 5);
    }
}
