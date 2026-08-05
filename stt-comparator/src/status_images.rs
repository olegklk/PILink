// PI Link — status images for SessionView header.
//
// Loads PNG images at startup and stores them as egui TextureHandles.
// Each image maps to a SessionStatus variant for the header indicator.

use eframe::egui;
use crate::session::SessionStatus;

/// Paths to status images (relative to crate root via include_bytes!).
/// All images are in Images/small_93x124/ directory.
const IMG_IDLE: &[u8]     = include_bytes!("../../Images/small_93x124/idle_thinking_small.png");
const IMG_WORKING: &[u8]  = include_bytes!("../../Images/small_93x124/thinking_small.png");
const IMG_WAITING: &[u8]  = include_bytes!("../../Images/small_93x124/waiting_small.png");
const IMG_DONE: &[u8]     = include_bytes!("../../Images/small_93x124/found_it_small.png");
const IMG_READING: &[u8]  = include_bytes!("../../Images/small_93x124/reading_small.png");
const IMG_TOOLS: &[u8]    = include_bytes!("../../Images/small_93x124/tools_small.png");
const IMG_ASSISTANT: &[u8] = include_bytes!("../../Images/small_93x124/assistant_small.png");
const IMG_DEBUG: &[u8]    = include_bytes!("../../Images/small_93x124/debug_small.png");

/// Manages loaded status image textures.
pub struct StatusImages {
    pub idle: egui::TextureHandle,
    pub working: egui::TextureHandle,
    pub waiting: egui::TextureHandle,
    pub done: egui::TextureHandle,
    pub reading: egui::TextureHandle,
    pub tools: egui::TextureHandle,
    pub assistant: egui::TextureHandle,
    pub debug: egui::TextureHandle,
}

impl StatusImages {
    /// Load all status images from embedded PNG bytes.
    /// Must be called after egui context is available (in App::new or first frame).
    pub fn load(ctx: &egui::Context) -> Self {
        Self {
            idle:      load_png(ctx, IMG_IDLE, "status_idle"),
            working:   load_png(ctx, IMG_WORKING, "status_working"),
            waiting:   load_png(ctx, IMG_WAITING, "status_waiting"),
            done:      load_png(ctx, IMG_DONE, "status_done"),
            reading:   load_png(ctx, IMG_READING, "status_reading"),
            tools:     load_png(ctx, IMG_TOOLS, "status_tools"),
            assistant: load_png(ctx, IMG_ASSISTANT, "status_assistant"),
            debug:     load_png(ctx, IMG_DEBUG, "status_debug"),
        }
    }

    /// Get the texture for a given session status.
    pub fn for_status(&self, status: &SessionStatus) -> &egui::TextureHandle {
        match status {
            SessionStatus::Working => &self.working,
            SessionStatus::WaitingUserInput => &self.waiting,
            SessionStatus::Done => &self.done,
        }
    }
}

/// Decode a PNG from embedded bytes and create an egui texture.
fn load_png(ctx: &egui::Context, bytes: &[u8], name: &str) -> egui::TextureHandle {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("Failed to decode status PNG")
        .to_rgba8();
    let (w, h) = img.dimensions();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR)
}
