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
        //    The primary font is `theme::ACTIVE_FONT` (see theme.rs); its base
        //    body size drives every `FONT_*` constant. Press Start 2P is the
        //    fallback, used for any glyph the primary font lacks.
        let homevideo_bytes = include_bytes!("../assets/fonts/RobotikaPixelGreek-nAWJR.otf");
        let homevideo_bold_bytes = include_bytes!("../assets/fonts/HomeVideoBold-R90Dv.ttf");
        let ithaca_bytes = include_bytes!("../assets/fonts/Ithaca-LVB75.ttf");
        let pixel_bytes  = include_bytes!("../assets/fonts/PressStart2P-Regular.ttf");
        let primary = theme::ACTIVE_FONT.name();
        let bold_primary = theme::ACTIVE_FONT.bold_name();
        let fallback1 = theme::ActiveFont::Ithaca.name();
        let fallback2 = theme::ActiveFont::PressStart2P.name();
        eprintln!("[PI Link] primary font:  {} ({} bytes, base={})",
            primary, homevideo_bytes.len(), theme::font_base_size(theme::ACTIVE_FONT));
        eprintln!("[PI Link] bold variant:  {} ({} bytes)",
            bold_primary, homevideo_bold_bytes.len());
        eprintln!("[PI Link] fallback font: {} ({} bytes)", fallback1, ithaca_bytes.len());
        eprintln!("[PI Link] fallback font: {} ({} bytes)", fallback2, pixel_bytes.len());
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert(primary.into(), egui::FontData::from_static(homevideo_bytes));
        fonts
            .font_data
            .insert(bold_primary.into(), egui::FontData::from_static(homevideo_bold_bytes));
        fonts
            .font_data
            .insert(fallback1.into(), egui::FontData::from_static(ithaca_bytes));
        fonts
            .font_data
            .insert(fallback2.into(), egui::FontData::from_static(pixel_bytes));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().clear();
        fonts.families.entry(egui::FontFamily::Proportional).or_default().push(primary.into());
        fonts.families.entry(egui::FontFamily::Proportional).or_default().push(fallback2.into());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().clear();
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push(primary.into());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push(fallback2.into());

        // ── Custom bold-only family
        //    Render Markdown bold segments with real bold glyphs (not
        //    synthesised from the regular font).  We register
        //    `home_video_bold` as a **separate** family (NOT inside
        //    Proportional) so that `FontFamily::Name("home_video_bold")` in
        //    LayoutJob::sections resolves to it directly.  Putting it inside
        //    Proportional would be wrong — egui iterates family members in
        //    order and picks the FIRST one that has the missing glyphs,
        //    which would be the regular HomeVideo, silently skipping bold.
        fonts
            .families
            .entry(egui::FontFamily::Name(theme::FONT_FAMILY_BOLD.into()))
            .or_default()
            .push(bold_primary.into());
        eprintln!("[PI Link] font families: {:?}", fonts.families);
        cc.egui_ctx.set_fonts(fonts);

        Ok(Box::new(App::new()))
    }))
}
