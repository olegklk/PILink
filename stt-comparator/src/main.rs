// PI Link — main entry point.
//
// Modular architecture:
//   app.rs          — state machine, mode management, key dispatch
//   theme.rs        — colors, fonts, styles
//   stt.rs          — STT engine (sherpa-onnx streaming WebSocket)
//   voice_input.rs  — reusable voice input component
//   session.rs      — session types, PI RPC thin client
//   dashboard.rs    — dashboard layout with focusable sections

#![allow(dead_code)]

mod app;
mod context_menu;
mod cursor_list;
mod dashboard;
mod harness_registry;
mod hint_bar;
mod model_selector;
mod on_screen_keyboard;
mod platform;
mod project_manager;
mod screen_header;
mod session;
mod sessions_view;
mod stt;
mod theme;
mod voice_input;

use crate::app::App;
use crate::theme::{SCREEN_H, SCREEN_W};

fn main() -> eframe::Result {
    eprintln!("[PI Link] start args={:?}", std::env::args().collect::<Vec<_>>());
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([SCREEN_W, SCREEN_H])
            .with_resizable(false)
            .with_fullscreen(false),
        ..Default::default()
    };
    eframe::run_native("PI Link", opts, Box::new(move |cc| {
        // ── Load fonts ────────────────────────────────────────────
        //
        //  Three font families, each with its own base_size (see theme.rs):
        //
        //  1. UI     — F77 Minecraft  (base 14.0) — hint bar, menus, etc.
        //  2. HEADING — Ithaca        (base 18.0) — screen-header titles,
        //                                          dialog titles, model selector.
        //  3. MSG    — F77Minecraft      (base 12.0) — session message body
        //                                          (assistant, user, tool, system).
        //
        //  To swap any font:
        //    a) Replace the TTF in `assets/fonts/`
        //    b) Update the `include_bytes!` path below
        //    c) Update `base_size` in the corresponding FontFamilyDef in theme.rs
        //       — all FONT_* constants rescale automatically.

        // ── 1. UI font: F77 Minecraft ────────────────────────────────
        let ui_regular_bytes = include_bytes!("../assets/fonts/F77MinecraftRegular-0VYv.ttf");

        // ── 2. Heading font: Ithaca (replaces the old "bold" slot) ───
        let heading_font_bytes = include_bytes!("../assets/fonts/Ithaca-LVB75.ttf");

        // ── 3. Message fonts ─────────────────────────────────────────
        let msg_regular_bytes = include_bytes!("../assets/fonts/F77MinecraftRegular-0VYv.ttf");
        let msg_bold_bytes    = include_bytes!("../assets/fonts/HomeVideoBold-R90Dv.ttf");

        eprintln!("[PI Link] fonts:");
        eprintln!("  ui:      {} ({} bytes, base={})", theme::UI.family, ui_regular_bytes.len(), theme::UI.base);
        eprintln!("  heading: {} ({} bytes, base={})", theme::HEADING.family, heading_font_bytes.len(), theme::HEADING.base);
        eprintln!("  msg:     {} ({} bytes, base={})", theme::MSG.family, msg_regular_bytes.len(), theme::MSG.base);
        eprintln!("  msg_bold: {} ({} bytes, base={})", theme::MSG.bold, msg_bold_bytes.len(), theme::MSG.base);

        let mut fonts = egui::FontDefinitions::default();

        // ── Register font data ───────────────────────────────────────
        fonts.font_data.insert(theme::UI.family.into(), egui::FontData::from_static(ui_regular_bytes));
        fonts.font_data.insert(theme::HEADING.family.into(), egui::FontData::from_static(heading_font_bytes));
        fonts.font_data.insert(theme::MSG.family.into(), egui::FontData::from_static(msg_regular_bytes));
        fonts.font_data.insert(theme::MSG.bold.into(), egui::FontData::from_static(msg_bold_bytes));

        // ── Proportional + Monospace = UI font ───────────────────────
        fonts.families.entry(egui::FontFamily::Proportional).or_default().clear();
        fonts.families.entry(egui::FontFamily::Proportional).or_default().push(theme::UI.family.into());

        fonts.families.entry(egui::FontFamily::Monospace).or_default().clear();
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push(theme::UI.family.into());

        // ── Named families ───────────────────────────────────────────
        //  Each FontFamily::Name holds one primary font.  No fallback chain.

        // UI
        fonts.families.entry(egui::FontFamily::Name(theme::UI.family.into())).or_default()
            .push(theme::UI.family.into());

        // UI bold (same font — egui will synthesise)
        fonts.families.entry(egui::FontFamily::Name(theme::UI.bold.into())).or_default()
            .push(theme::UI.family.into());

        // Heading (Ithaca — used for screen-header, dialog, model-selector header)
        fonts.families.entry(egui::FontFamily::Name(theme::HEADING.family.into())).or_default()
            .push(theme::HEADING.family.into());

        // Message F77Minecraft
        fonts.families.entry(egui::FontFamily::Name(theme::MSG.family.into())).or_default()
            .push(theme::MSG.family.into());

        // Message bold (HomeVideoBold)
        fonts.families.entry(egui::FontFamily::Name(theme::MSG.bold.into())).or_default()
            .push(theme::MSG.bold.into());

        // Message heading (same as MSG_HEADING.family)
        fonts.families.entry(egui::FontFamily::Name(theme::MSG_HEADING.family.into())).or_default()
            .push(theme::MSG_HEADING.family.into());

        eprintln!("[PI Link] font families: {:?}", fonts.families);
        cc.egui_ctx.set_fonts(fonts);

        Ok(Box::new(App::new()))
    }))
}
