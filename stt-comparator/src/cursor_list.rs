// PI Link — reusable cursor-navigated vertical scroll list.
//
// Generic scrollable list with centered scrolling and wrap-around cursor.
//
// ## Scroll algorithm — absolute, per-frame computation
//
// `scrollY` is recomputed from scratch every frame from `cursor`, a cached
// **row pitch** (for cursor centring), and a cached **total content height**
// (for the scroll clamp).  Both cached values are measured from real egui
// layout output — never estimated from `n * row_pitch`.
//
//     cursor_center_y = (cursor + 0.5) * row_pitch
//     max_scroll      = max(0, total_content_h − viewport_h)
//     scrollY         = clamp(cursor_center_y − viewport_h / 2, 0, max_scroll)
//
// ### Why two separate cached values?
//
// `row_pitch` (= distance between tops of consecutive rows) is used to find
// the cursor's vertical centre.  `total_content_h` is used to clamp the
// scroll so the last row is always reachable.  Computing the latter as
// `n * row_pitch` is WRONG when spacing is only applied *between* rows
// (real height = n·h + (n−1)·s, but n·pitch = n·(h+s) overcounts by one
// spacing — or undercounts badly if pitch omits spacing).  Instead we use
// egui's own `ScrollAreaOutput.content_size.y`, which is always exact.
//
// ### Measurement
//
// Both values are captured inside the single render pass:
//   - `row_pitch`    = `y_start[1] − y_start[0]`  (content-space, scroll-invariant)
//   - `total_content_h` = `output.content_size.y`  (egui's authoritative measure)
//
// Because `scroll_offset` must be known *before* rendering, the cached
// values from the **previous frame** drive the current frame's offset.
// Frame 1 uses a font-based estimate (slightly off, one frame only); from
// frame 2 onward both values are exact.
//
// ### Cache invalidation
//
// The cache is invalidated when the body font size changes, so a theme
// font swap triggers a fresh measurement automatically.
//
// ### Edge behaviour (natural consequence of clamping with real content_h)
//   - Cursor near top  → scrollY = 0   → cursor near viewport top.
//   - Cursor near bot  → scrollY = max → cursor near viewport bot, LAST ROW ALWAYS VISIBLE.
//   - Cursor middle    → scrollY centres cursor.
//   - Wrap-around      → scrollY jumps in one step.

use eframe::egui;

// ── CursorList ──────────────────────────────────────────────────────────

pub struct CursorList {
    /// Index of the navigation cursor.
    cursor: usize,
    /// Row pitch (distance between tops of consecutive rows), captured
    /// from the previous render frame.  `None` only before the first draw.
    cached_row_pitch: Option<f32>,
    /// Total content height from the previous frame's
    /// `ScrollAreaOutput.content_size.y`.  Used as the exact scroll clamp
    /// ceiling so the last row is always reachable.  `None` before first draw.
    cached_content_h: Option<f32>,
    /// Body font size that was current when the caches were last filled.
    /// Used to invalidate both caches when the theme font changes.
    cached_font_size: Option<f32>,
}

impl CursorList {
    pub fn new() -> Self {
        Self {
            cursor: 0,
            cached_row_pitch: None,
            cached_content_h: None,
            cached_font_size: None,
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

    // ── First-frame fallback ─────────────────────────────────────────────

    /// Pure-glyph estimate used only on the very first frame, before any
    /// real measurement is available.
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
        glyph_height * 1.5 + row_spacing
    }

    // ── Scroll offset (pure function) ────────────────────────────────────

    /// `total_content_h` — exact total height of the scrollable content
    /// (from the previous frame's egui measurement).  Falls back to
    /// `n * row_pitch` only when no measurement is cached yet.
    fn compute_scroll_offset(
        cursor: usize,
        row_pitch: f32,
        viewport_h: f32,
        n: usize,
        total_content_h: Option<f32>,
    ) -> f32 {
        if n == 0 || row_pitch <= 0.0 {
            return 0.0;
        }
        let cursor_center_y = (cursor as f32 + 0.5) * row_pitch;
        let total = total_content_h.unwrap_or(n as f32 * row_pitch);
        let max_scroll = (total - viewport_h).max(0.0);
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

        ui.allocate_ui(
            egui::vec2(ui.available_width().max(0.0), content_h),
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
                    // Invalidate measurements; `cached_font_size` is refreshed
                    // unconditionally at the end of draw(), so no need to clear it here.
                    self.cached_row_pitch = None;
                    self.cached_content_h = None;
                }

                // ── Row pitch: cached (accurate) or first-frame estimate ─
                let row_pitch = self
                    .cached_row_pitch
                    .unwrap_or_else(|| Self::estimate_row_pitch(ui, row_spacing));

                // ── Scroll offset (driven by previous frame's measurements) ─
                let scroll_offset = Self::compute_scroll_offset(
                    self.cursor,
                    row_pitch,
                    content_h,
                    n,
                    self.cached_content_h,
                );

                let sa = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_offset(egui::vec2(0.0, scroll_offset));

                // ── Single render pass; also measures pitch ──────────────
                // `y_start[i] = ui.cursor().min.y` just before row i is
                // drawn.  Both are content-space coordinates inside the
                // ScrollArea, so `y_start[1] − y_start[0]` is invariant
                // to `scroll_offset` (transform cancels).
                let mut first_row_start: Option<f32> = None;
                let mut measured_pitch: Option<f32> = None;

                let output = sa.show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.spacing_mut().item_spacing.y = row_spacing;

                        for (i, item) in items.iter().enumerate() {
                            let y_start = ui.cursor().min.y;

                            // Capture pitch: distance between starts of
                            // row 0 and row 1.  O(1) per frame.
                            if measured_pitch.is_none() {
                                if first_row_start.is_none() {
                                    first_row_start = Some(y_start);
                                } else if let Some(y0) = first_row_start {
                                    let p = y_start - y0;
                                    if p > 0.0 {
                                        measured_pitch = Some(p);
                                    }
                                }
                            }

                            render_row(ui, i, item, i == self.cursor);
                        }
                    });
                });

                // ── Persist measurements for the next frame ──────────────
                // `content_size.y` is egui's authoritative total content
                // height — it accounts for every row's real widget height
                // AND the inter-row spacing exactly as laid out.  Using it
                // for `max_scroll` guarantees the last row is always
                // scrollable into view (no hidden rows at the bottom).
                if let Some(pitch) = measured_pitch {
                    self.cached_row_pitch = Some(pitch);
                }
                self.cached_content_h = Some(output.content_size.y);
                self.cached_font_size = current_font_size;
            },
        );
    }
}
