// PI Link — reusable cursor-navigated vertical scroll list.
//
// Generic scrollable list with centered scrolling and wrap-around cursor.
// Used as the base for ModelSelector and any other screen that needs
// "navigate items with ↑/↓, select with A".
//
// Generic over item rendering: the caller provides a closure that draws
// each row.

use eframe::egui;

// ── CursorList ──────────────────────────────────────────────────────────

pub struct CursorList {
    /// Index of the navigation cursor.
    cursor: usize,
}

impl CursorList {
    pub fn new() -> Self {
        Self { cursor: 0 }
    }

    /// Reset cursor to a given index (clamped to length).
    pub fn set_cursor(&mut self, index: usize, len: usize) {
        self.cursor = index.min(len.saturating_sub(1));
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Sync cursor with a "selected" index (e.g. current active item).
    /// If the selected item is present, cursor moves there.
    pub fn sync_with_selected(&mut self, selected: usize, len: usize) {
        if len > 0 {
            self.cursor = selected.min(len - 1);
        }
    }

    /// Move cursor up with wrap-around.
    pub fn focus_up(&mut self, n: usize) {
        if n == 0 { return; }
        self.cursor = if self.cursor == 0 { n - 1 } else { self.cursor - 1 };
    }

    /// Move cursor down with wrap-around.
    pub fn focus_down(&mut self, n: usize) {
        if n == 0 { return; }
        self.cursor = (self.cursor + 1) % n;
    }

    /// Compute the scroll offset that keeps the cursor centred.
    /// Pins to top/bottom edges when near the boundaries.
    pub fn scroll_offset(&self, n: usize, viewport_h: f32, row_h: f32) -> f32 {
        let visible_rows = (viewport_h / row_h).floor().max(1.0) as usize;
        let half = visible_rows / 2;

        if n <= visible_rows {
            return 0.0;
        }

        if self.cursor < half {
            0.0
        } else if self.cursor > n - (visible_rows - half) {
            (n - visible_rows) as f32 * row_h
        } else {
            (self.cursor as f32 - half as f32) * row_h
        }
    }

    /// Render the scrollable list.
    ///
    /// `row_height` — height per row (including spacing).
    /// `viewport_h` — available height for the list area.
    /// `render_row` — closure called for each visible item:
    ///   `(ui, index, item, is_cursor) -> ()`
    pub fn draw<T>(
        &mut self,
        ui: &mut egui::Ui,
        items: &[T],
        viewport_h: f32,
        row_height: f32,
        row_spacing: f32,
        render_row: impl FnOnce(&mut egui::Ui, &[T], usize, usize),
    ) {
        let n = items.len();
        let content_h = viewport_h.max(0.0);

        ui.allocate_ui(
            egui::vec2(ui.available_width().max(0.0), content_h),
            |ui| {
                if n == 0 {
                    return; // caller should show "empty" state externally
                }

                let scroll_offset = self.scroll_offset(n, content_h, row_height);
                let sa = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_offset(egui::vec2(0.0, scroll_offset));

                sa.show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.spacing_mut().item_spacing.y = row_spacing;
                        render_row(ui, items, self.cursor, n);
                    });
                });
            },
        );
    }
}
