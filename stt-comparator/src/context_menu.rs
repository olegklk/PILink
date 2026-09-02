// PI Link — reusable context menu component (stateful widget).
//
// A centered popup menu with selectable items. Used by:
//   - ProjectManage dialog (Stop/Open/Remove)
//   - SendAs dialog (Steer/Follow-up/Draft)
//
// The component owns its cursor state and reads keyboard input from ctx.
// The caller only needs to handle the returned action.

use crate::theme::*;
use eframe::egui;

/// One menu item: label + whether it's enabled (selectable).
/// Optional `checked` renders a checkmark (✓) before the label to
/// indicate a toggled-on state (used for boolean settings).
pub struct MenuItem<'a> {
    pub label: &'a str,
    pub enabled: bool,
    pub checked: Option<bool>,
}

impl<'a> MenuItem<'a> {
    pub const fn new(label: &'a str, enabled: bool) -> Self {
        Self {
            label,
            enabled,
            checked: None,
        }
    }

    /// Attach a checked/unchecked indicator (renders ✓ / ☐).
    pub const fn with_checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
}

/// Action returned by `ContextMenu::show()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// No action — nothing happened this frame.
    None,
    /// User selected an item by index.
    Selected(usize),
    /// User cancelled (B/Esc).
    Cancelled,
}

/// A stateful context menu widget.
///
/// Stores its own cursor position and reads keyboard input from egui context.
/// The caller creates one, then calls `show()` each frame while the dialog
/// should be visible. When `show()` returns `Selected` or `Cancelled`, the
/// caller drops the `ContextMenu` (or re-creates it for next use).
pub struct ContextMenu {
    cursor: usize,
}

impl ContextMenu {
    /// Create a new context menu with cursor at position 0.
    pub fn new() -> Self {
        Self { cursor: 0 }
    }

    /// Create a new context menu with a specific initial cursor position.
    pub fn with_cursor(cursor: usize) -> Self {
        Self { cursor }
    }

    /// Draw the menu and handle keyboard input. Returns the action taken this frame.
    ///
    /// `title` — header shown at the top.
    /// `items` — menu entries. Disabled items are skipped during navigation.
    /// `border_color` — accent color for the dialog border.
    /// `width` — fixed width of the dialog.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        items: &[MenuItem],
        border_color: egui::Color32,
        width: f32,
    ) -> MenuAction {
        // ── Read keyboard input from ctx ──────────────────────────────
        let mut up = false;
        let mut down = false;
        let mut yes = false;
        let mut no = false;
        ctx.input(|i| {
            for ev in i.events.iter() {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = ev
                {
                    match key {
                        egui::Key::ArrowUp => up = true,
                        egui::Key::ArrowDown => down = true,
                        egui::Key::Enter | egui::Key::Space => yes = true,
                        egui::Key::Escape => no = true,
                        _ => {}
                    }
                }
            }
        });

        // ── Cursor navigation (skip disabled items) ──────────────────
        let enabled_indices: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.enabled)
            .map(|(i, _)| i)
            .collect();

        if up && !enabled_indices.is_empty() {
            let pos = enabled_indices
                .iter()
                .position(|&i| i == self.cursor)
                .unwrap_or(0);
            let prev = if pos == 0 {
                enabled_indices.len() - 1
            } else {
                pos - 1
            };
            self.cursor = enabled_indices[prev];
        }
        if down && !enabled_indices.is_empty() {
            let pos = enabled_indices
                .iter()
                .position(|&i| i == self.cursor)
                .unwrap_or(0);
            let next = (pos + 1) % enabled_indices.len();
            self.cursor = enabled_indices[next];
        }

        // ── Draw ─────────────────────────────────────────────────────
        egui::Window::new("context_menu")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(
                egui::Frame::default()
                    .fill(PANEL_BG)
                    .stroke(egui::Stroke::new(DIALOG_BORDER_W, border_color))
                    .rounding(egui::Rounding::same(DIALOG_ROUNDING))
                    .inner_margin(egui::Margin::same(DIALOG_PADDING)),
            )
            .title_bar(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.vertical_centered(|ui| {
                    // Title
                    ui.label(
                        egui::RichText::new(title)
                            .color(ACCENT)
                            .size(FONTS.ui.main_size())
                            .strong(),
                    );
                    ui.add_space(8.0);

                    // Menu items
                    for (i, item) in items.iter().enumerate() {
                        let is_cursor = i == self.cursor;
                        let prefix = if is_cursor { "→ " } else { "  " };
                        let col = if !item.enabled {
                            DIM
                        } else if is_cursor {
                            ACCENT
                        } else {
                            WHITE
                        };
                        // Checkmark indicator for toggle items
                        let check_str = match item.checked {
                            Some(true) => "✓ ",
                            Some(false) => "☐ ",
                            None => "",
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(
                                egui::RichText::new(prefix)
                                    .color(if is_cursor { ACCENT } else { DIM })
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                            if !check_str.is_empty() {
                                ui.label(
                                    egui::RichText::new(check_str)
                                        .color(col)
                                        .size(FONTS.ui.main_size())
                                        .strong(),
                                );
                            }
                            ui.label(
                                egui::RichText::new(item.label)
                                    .color(col)
                                    .size(FONTS.ui.main_size())
                                    .strong(),
                            );
                        });
                        if i < items.len() - 1 {
                            ui.add_space(2.0);
                        }
                    }

                    ui.add_space(8.0);
                    // Hint
                    ui.label(
                        egui::RichText::new("A: Select  B: Cancel")
                            .color(MUTED)
                            .size(FONTS.ui.dim_size()),
                    );
                });
            });

        // ── Determine action ─────────────────────────────────────────
        if no {
            MenuAction::Cancelled
        } else if yes && items.get(self.cursor).map(|i| i.enabled).unwrap_or(false) {
            MenuAction::Selected(self.cursor)
        } else {
            MenuAction::None
        }
    }
}
