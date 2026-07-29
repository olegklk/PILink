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
mod cursor_list;
mod dashboard;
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
        // ── Load retro pixel font (Press Start 2P) ────────────────
        //    Supports Latin + Cyrillic. Pixel-console aesthetic out of the box.
        let font_bytes = include_bytes!("../assets/fonts/PressStart2P-Regular.ttf");
        eprintln!("[PI Link] font: {} bytes", font_bytes.len());
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("press_start_2p".into(), egui::FontData::from_static(font_bytes));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().clear();
        fonts.families.entry(egui::FontFamily::Proportional).or_default().push("press_start_2p".into());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().clear();
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push("press_start_2p".into());
        eprintln!("[PI Link] font families: {:?}", fonts.families);
        cc.egui_ctx.set_fonts(fonts);

        Ok(Box::new(App::new()))
    }))
}
