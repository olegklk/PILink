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

mod abbreviations;
mod answer_selector;
mod app;
mod context_menu;
mod cursor_list;
mod dashboard;
mod discovery;
mod harness_registry;
mod hint_bar;
mod model_selector;
mod on_screen_keyboard;
mod platform;
mod project_manager;
mod provider_selector;
mod screen_header;
mod session;
mod sessions_view;
mod sounds;
mod status_images;
mod stt;
mod text_processor;
mod theme;
mod voice_input;

use crate::app::App;
use crate::theme::{FONTS, SCREEN_H, SCREEN_W};

fn main() -> eframe::Result {
    eprintln!(
        "[PI Link] start args={:?}",
        std::env::args().collect::<Vec<_>>()
    );
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([SCREEN_W, SCREEN_H])
            .with_resizable(false)
            .with_fullscreen(false),
        ..Default::default()
    };
    eframe::run_native(
        "PI Link",
        opts,
        Box::new(move |cc| {
            // ── Load fonts ────────────────────────────────────────────
            //
            //  Four font groups (see theme::FONTS for configuration):
            //
            //  1. UI      — F77 Minecraft   — app chrome, keyboard, hint bar
            //  2. HEADING  — Ithaca          — screen-header titles, dialog titles
            //  3. MSG      — EpilepsySans    — session message body
            //  4. MSG_BOLD — EpilepsySansBold — bold text in messages
            //
            //  To swap any font:
            //    a) Replace the TTF in `assets/fonts/`
            //    b) Update the `include_bytes!` path below
            //    c) Update `base` in the corresponding FontSpec in theme::FONTS
            //       — all sizes rescale automatically via scale multipliers.

            let ui_bytes = include_bytes!("../assets/fonts/F77MinecraftRegular-0VYv.ttf");
            let heading_bytes = include_bytes!("../assets/fonts/Ithaca-LVB75.ttf");
            let msg_regular_bytes = include_bytes!("../assets/fonts/EpilepsySans-g0P4.ttf");
            let msg_italic_bytes = include_bytes!("../assets/fonts/FairfaxSerif-vaxE.ttf");
            let msg_bold_bytes = include_bytes!("../assets/fonts/EpilepsySansBold-o0W4.ttf");
            let msg_mono_bytes = include_bytes!("../assets/fonts/Unifontexmono-lxY45.ttf");

            eprintln!("[PI Link] fonts:");
            eprintln!(
                "  ui:       {} ({} bytes, base={})",
                FONTS.ui.font.family,
                ui_bytes.len(),
                FONTS.ui.font.base
            );
            eprintln!(
                "  heading:  {} ({} bytes, base={})",
                FONTS.header.font.family,
                heading_bytes.len(),
                FONTS.header.font.base
            );
            eprintln!(
                "  msg:      {} ({} bytes, base={})",
                FONTS.msg.regular.family,
                msg_regular_bytes.len(),
                FONTS.msg.regular.base
            );
            eprintln!(
                "  msg_italic: {} ({} bytes, base={})",
                FONTS.msg.italic.family,
                msg_italic_bytes.len(),
                FONTS.msg.italic.base
            );
            eprintln!(
                "  msg_bold: {} ({} bytes, base={})",
                FONTS.msg.bold.family,
                msg_bold_bytes.len(),
                FONTS.msg.bold.base
            );
            eprintln!(
                "  msg_mono: {} ({} bytes, base={})",
                FONTS.msg.mono.family,
                msg_mono_bytes.len(),
                FONTS.msg.mono.base
            );

            let mut fonts = egui::FontDefinitions::default();

            // ── Register font data ───────────────────────────────────────
            fonts.font_data.insert(
                FONTS.ui.font.family.into(),
                egui::FontData::from_static(ui_bytes),
            );
            fonts.font_data.insert(
                FONTS.header.font.family.into(),
                egui::FontData::from_static(heading_bytes),
            );
            fonts.font_data.insert(
                FONTS.msg.regular.family.into(),
                egui::FontData::from_static(msg_regular_bytes),
            );
            fonts.font_data.insert(
                FONTS.msg.italic.family.into(),
                egui::FontData::from_static(msg_italic_bytes),
            );
            fonts.font_data.insert(
                FONTS.msg.bold.family.into(),
                egui::FontData::from_static(msg_bold_bytes),
            );
            fonts.font_data.insert(
                FONTS.msg.mono.family.into(),
                egui::FontData::from_static(msg_mono_bytes),
            );
            fonts.font_data.insert(
                FONTS.msg.heading.family.into(),
                egui::FontData::from_static(heading_bytes),
            );

            // ── Proportional + Monospace = UI font ───────────────────────
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .clear();
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push(FONTS.ui.font.family.into());

            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .clear();
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push(FONTS.msg.mono.family.into());

            // ── Named families ───────────────────────────────────────────

            // UI
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.ui.font.family.into()))
                .or_default()
                .push(FONTS.ui.font.family.into());

            // UI bold — same font data, egui synthesises bold when .strong() is used

            // Heading (Ithaca)
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.header.font.family.into()))
                .or_default()
                .push(FONTS.header.font.family.into());

            // Message regular
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.msg.regular.family.into()))
                .or_default()
                .push(FONTS.msg.regular.family.into());

            // Message italic
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.msg.italic.family.into()))
                .or_default()
                .push(FONTS.msg.italic.family.into());

            // Message bold
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.msg.bold.family.into()))
                .or_default()
                .push(FONTS.msg.bold.family.into());

            // Message mono
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.msg.mono.family.into()))
                .or_default()
                .push(FONTS.msg.mono.family.into());

            // Message heading
            fonts
                .families
                .entry(egui::FontFamily::Name(FONTS.msg.heading.family.into()))
                .or_default()
                .push(FONTS.msg.heading.family.into());

            eprintln!("[PI Link] font families: {:?}", fonts.families);
            cc.egui_ctx.set_fonts(fonts);

            Ok(Box::new(App::new()))
        }),
    )
}
