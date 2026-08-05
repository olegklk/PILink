// PI Link — reusable cursor-navigated vertical scroll list.
//
// Generic scrollable list with centered scrolling and wrap-around cursor.
//
// ## Scroll algorithm — absolute, per-frame computation
//
// `scrollY` is recomputed from scratch every frame from `cursor` and two
// cached, real-measured values:
//
//     row_pitch       = (total_content_h + row_spacing) / n
//     cursor_center_y = cursor * row_pitch + (row_pitch - row_spacing) / 2
//     max_scroll      = max(0, total_content_h − viewport_h)
//     scrollY         = clamp(cursor_center_y − viewport_h / 2, 0, max_scroll)
//
// ### Why derive row_pitch from content_size, not from `ui.cursor()`?
//
// egui's `ui.cursor().min.y` after a widget returns the position **before**
// `item_spacing` is applied to the next widget.  So `y_start[1] − y_start[0]`
// measures the widget height *without* spacing — too small by `row_spacing`.
// A too-small pitch makes the cursor-centring asymmetric: the cursor locks
// at the visual centre going DOWN from the top, but locks several rows
// below centre going UP from the bottom (because the clamp ceiling is
// reached too early in cursor-index space).
//
// Instead we derive pitch from egui's authoritative `content_size.y`:
//
//     total = n·h + (n−1)·s        (egui measures this exactly)
//     pitch = h + s = (total + s) / n   (algebraic identity)
//
// This is exact regardless of when egui applies spacing internally.
//
// ### Why centre the widget, not the cell?
//
// `cursor_center_y = cursor * pitch + h / 2`  (where `h = pitch − s`)
// places the cursor's *widget* (the text) at the viewport centre, not the
// widget-plus-trailing-spacing "cell".  With this formula the down-lock
// and up-lock cursor indices sum to exactly `n − 1` — i.e. the cursor
// locks at the same distance from both edges.  Fully symmetric.
//
// ### Caching & first frame
//
// `total_content_h` comes from the *previous* frame's
// `ScrollAreaOutput.content_size.y` (scroll_offset must be known before
// rendering, so a 1-frame lag is unavoidable).  Frame 1 uses a font-based
// estimate; from frame 2 onward the value is exact.  The cache is
// invalidated when the body font size changes.
//
// Edge behaviour (natural consequence of clamping with real content_h):
//   - Cursor near top  → scrollY = 0   → cursor near viewport top.
//   - Cursor near bot  → scrollY = max → cursor near viewport bot (last row reachable).
//   - Cursor middle    → scrollY centres cursor; locks symmetric at both ends.
//   - Wrap-around      → scrollY jumps in one step.

use eframe::egui;
use crate::theme::{PANEL_MARGIN_H, SCROLLBAR_MARGIN};

// ── CursorList ──────────────────────────────────────────────────────────

pub struct CursorList {
    /// Index of the navigation cursor.
    cursor: usize,
    /// Total content height from the previous frame's
    /// `ScrollAreaOutput.content_size.y`.  Drives both `row_pitch` and
    /// `max_scroll`.  `None` before the first draw.
    cached_content_h: Option<f32>,
    /// Body font size that was current when `cached_content_h` was measured.
    /// Used to invalidate the cache when the theme font changes.
    cached_font_size: Option<f32>,
    /// Last row_spacing passed to `draw()` — needed by `page_size()`
    /// to derive the row pitch.
    last_row_spacing: f32,
    /// Last viewport height passed to `draw()` — the page size for
    /// page up/down navigation.
    last_viewport_h: f32,
}

impl CursorList {
    pub fn new() -> Self {
        Self {
            cursor: 0,
            cached_content_h: None,
            cached_font_size: None,
            last_row_spacing: 0.0,
            last_viewport_h: 0.0,
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Reset cursor to a given index (clamped to length).
    pub fn set_cursor(&mut self, index: usize, len: usize) {
        self.cursor = index.min(len.saturating_sub(1));
    }

    /// Sync cursor with a "selected" index (e.g. current active item).
    pub fn sync_with_selected(&mut self, selected: usize, len: usize) {
        if len > 0 {
            self.cursor = selected.min(len - 1);
        }
    }

    /// Move cursor up with wrap-around.
    pub fn focus_up(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.cursor = if self.cursor == 0 { n - 1 } else { self.cursor - 1 };
    }

    /// Move cursor down with wrap-around.
    pub fn focus_down(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.cursor = (self.cursor + 1) % n;
    }

    /// Number of rows visible in the current viewport.  Derived from the
    /// cached content height and the last viewport size — no caller has to
    /// know the row pitch.  Returns 1 as a floor.
    pub fn page_size(&self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let pitch = match self.cached_content_h {
            Some(total) => (total + self.last_row_spacing) / n as f32,
            None => return 1,
        };
        if pitch <= 0.0 {
            return 1;
        }
        ((self.last_viewport_h / pitch).floor() as usize).max(1)
    }

    /// Move cursor up by one page (visible rows).  **Clamps** at the top:
    /// if fewer than a full page remains above the cursor, it stops at
    /// row 0 instead of wrapping.  (Wrap-around is reserved for the
    /// single-step `focus_up`/`focus_down`; a page jump that wrapped
    /// would be disorienting.)
    pub fn page_up(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        let step = self.page_size(n).min(n);
        self.cursor = self.cursor.saturating_sub(step);
    }

    /// Move cursor down by one page (visible rows).  **Clamps** at the
    /// bottom: if fewer than a full page remains below the cursor, it
    /// stops at the last row instead of wrapping.
    pub fn page_down(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        let step = self.page_size(n).min(n);
        self.cursor = (self.cursor + step).min(n - 1);
    }

    // ── First-frame fallback ─────────────────────────────────────────────

    /// Pure-glyph estimate used only on the very first frame, before any
    /// real measurement is available.  The value only needs to be close
    /// enough for one frame; from frame 2 the exact derived pitch is used.
    fn estimate_row_pitch(ui: &egui::Ui, row_spacing: f32) -> f32 {
        let glyph_height = ui.fonts(|f| {
            let body_size = ui
                .style()
                .text_styles
                .get(&egui::TextStyle::Body)
                .map(|fid| fid.size)
                .unwrap_or(12.0);
            f.layout_no_wrap(
                "Mg".to_string(),
                egui::FontId::proportional(body_size),
                egui::Color32::WHITE,
            )
            .size()
            .y
        });
        // Widget height ≈ glyph + ~50 % widget padding; pitch = widget + spacing.
        glyph_height * 1.5 + row_spacing
    }

    // ── Scroll offset (pure function) ────────────────────────────────────

    /// Compute scroll offset from cached measurements.
    ///
    /// `total_content_h` — exact total height from the previous frame's
    /// egui layout.  Falls back to a rough `n * estimate` only on frame 1.
    fn compute_scroll_offset(
        cursor: usize,
        total_content_h: Option<f32>,
        n: usize,
        viewport_h: f32,
        row_spacing: f32,
        fallback_pitch: f32,
    ) -> f32 {
        if n == 0 {
            return 0.0;
        }

        // Derive row_pitch from the exact total content height:
        //   total = n·h + (n−1)·s = n·(h+s) − s = n·pitch − s
        //   ⟹ pitch = (total + s) / n
        let row_pitch = match total_content_h {
            Some(total) if n > 0 => (total + row_spacing) / n as f32,
            _ => fallback_pitch,
        };
        if row_pitch <= 0.0 {
            return 0.0;
        }

        // Widget height (without spacing): h = pitch − s.
        let widget_h = (row_pitch - row_spacing).max(0.0);
        // Centre of the cursor's *widget* in content space:
        //   row i spans [i·pitch, i·pitch + h], centre = i·pitch + h/2.
        let cursor_center_y = cursor as f32 * row_pitch + widget_h / 2.0;

        let max_scroll = (total_content_h.unwrap_or(n as f32 * row_pitch) - viewport_h).max(0.0);
        (cursor_center_y - viewport_h / 2.0).clamp(0.0, max_scroll)
    }

    // ── Rendering ────────────────────────────────────────────────────────

    /// Render the scrollable list.
    ///
    /// `viewport_h`  — available height for the list area (already excluding
    ///                 any bottom hint bar reservation by the caller).
    /// `row_spacing` — vertical spacing between rows (`item_spacing.y`).
    /// `render_row`  — called once per item: `(ui, index, &item, is_cursor)`.
    pub fn draw<T>(
        &mut self,
        ui: &mut egui::Ui,
        items: &[T],
        viewport_h: f32,
        row_spacing: f32,
        mut render_row: impl FnMut(&mut egui::Ui, usize, &T, bool),
    ) {
        let n = items.len();
        let content_h = viewport_h.max(0.0);

        // Remember for page up/down size computation.
        self.last_viewport_h = content_h;
        self.last_row_spacing = row_spacing;

        // Extend the ScrollArea rect to the right so the scrollbar sits
        // SCROLLBAR_MARGIN from the screen edge instead of PANEL_MARGIN_H.
        let avail_w = ui.available_width().max(0.0);
        let scroll_w = avail_w + PANEL_MARGIN_H - SCROLLBAR_MARGIN;
        let scroll_rect = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(scroll_w, content_h),
        );

        ui.allocate_new_ui(
            egui::UiBuilder::new().max_rect(scroll_rect),
            |ui| {
                if n == 0 {
                    return;
                }

                // ── Body font size → cache invalidation key ──────────────
                let current_font_size = ui
                    .style()
                    .text_styles
                    .get(&egui::TextStyle::Body)
                    .map(|fid| fid.size);

                let font_changed = current_font_size != self.cached_font_size;
                if font_changed {
                    // Invalidate; `cached_font_size` is refreshed at end of draw.
                    self.cached_content_h = None;
                }

                // ── Fallback pitch for the first frame only ──────────────
                let fallback_pitch = Self::estimate_row_pitch(ui, row_spacing);

                // ── Scroll offset (driven by previous frame's content_h) ─
                let scroll_offset = Self::compute_scroll_offset(
                    self.cursor,
                    self.cached_content_h,
                    n,
                    content_h,
                    row_spacing,
                    fallback_pitch,
                );

                let sa = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_offset(egui::vec2(0.0, scroll_offset));

                // ── Single render pass ────────────────────────────────────
                // Content width stays at avail_w; the extra rect width is
                // consumed by the scrollbar only.
                let output = sa.show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.set_width(avail_w);
                        ui.spacing_mut().item_spacing.y = row_spacing;

                        for (i, item) in items.iter().enumerate() {
                            render_row(ui, i, item, i == self.cursor);
                        }
                    });
                });

                // ── Persist exact total content height for next frame ────
                self.cached_content_h = Some(output.content_size.y);
                self.cached_font_size = current_font_size;
            },
        );
    }
}
