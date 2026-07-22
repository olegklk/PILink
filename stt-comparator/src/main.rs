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
mod dashboard;
mod session;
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
    eframe::run_native("PI Link", opts, Box::new(move |_cc| Ok(Box::new(App::new()))))
}
