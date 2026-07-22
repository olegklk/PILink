// PI Link — reusable VoiceInput component.
//
// Wraps the SttEngine with a voice-centric UI widget: status indicator,
// text display area, and button hints.  Can be embedded in any fullscreen
// mode (NewSession, AnswerSelector) where the user needs to input text.
//
// Key design: text_buffer holds the "committed" text from all past recordings.
// During active listening, the display appends the engine's live output.
// On stop, the engine's new text is flushed into text_buffer and the engine
// is reset for the next recording.

use eframe::egui;
use std::time::Instant;

use crate::stt::{SttEngine, SttPhase};
use crate::theme::*;

// ── VoiceInput state ────────────────────────────────────────────────────

pub struct VoiceInput {
    stt: SttEngine,
    /// Accumulated recognised text from ALL recordings (committed text).
    pub text_buffer: String,
    /// When was this component created (for warmup period).
    pub born: Instant,
    /// Scroll position for text area.
    scroll: f32,
    max_scroll: f32,
    user_scrolled: bool,
}

impl VoiceInput {
    pub fn new() -> Self {
        Self {
            stt: SttEngine::new(),
            text_buffer: String::new(),
            born: Instant::now(),
            scroll: 0.0,
            max_scroll: 0.0,
            user_scrolled: false,
        }
    }

    pub fn new_with_text(text: &str) -> Self {
        let mut vi = Self::new();
        vi.text_buffer = text.to_string();
        vi
    }

    /// Must be called every frame from update().
    pub fn update_engine(&mut self) {
        self.stt.poll_readiness();
        self.stt.poll_session();
    }

    pub fn phase(&self) -> SttPhase {
        self.stt.phase.clone()
    }

    /// Start listening.
    pub fn start(&mut self) {
        match self.stt.phase {
            SttPhase::Ready | SttPhase::Done => {
                self.stt.start_listening();
                self.scroll = 0.0;
                self.user_scrolled = false;
            }
            _ => {}
        }
    }

    /// Stop listening and flush engine text into text_buffer.
    pub fn stop(&mut self) {
        if self.stt.phase == SttPhase::Listening {
            self.stt.stop_listening();
            let new_text = self.stt.flush_text();
            if !new_text.is_empty() {
                if !self.text_buffer.is_empty() && !self.text_buffer.ends_with(' ') {
                    self.text_buffer.push(' ');
                }
                self.text_buffer.push_str(&new_text);
            }
        }
    }

    /// Toggle start/stop.
    pub fn toggle(&mut self) {
        match self.stt.phase {
            SttPhase::Listening => self.stop(),
            SttPhase::Ready | SttPhase::Done => self.start(),
            _ => {}
        }
    }

    /// Clear everything (text_buffer + engine state).
    pub fn clear_all(&mut self) {
        self.text_buffer.clear();
        self.stt.clear_text();
        self.scroll = 0.0;
        self.max_scroll = 0.0;
        self.user_scrolled = false;
    }

    pub fn scroll(&mut self, delta: f32) {
        if self.max_scroll <= 0.0 { return; }
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll);
        self.user_scrolled = self.scroll < self.max_scroll - 0.5;
    }

    /// Kill the STT server (call on app exit).
    pub fn kill_server(&mut self) {
        self.stt.kill_server();
    }

    pub fn is_ready_or_done(&self) -> bool {
        matches!(self.stt.phase, SttPhase::Ready | SttPhase::Done)
    }

    pub fn is_listening(&self) -> bool {
        self.stt.phase == SttPhase::Listening
    }

    // ── rendering ───────────────────────────────────────────────────────

    /// Draw the voice input widget into the given UI area.
    /// Returns engine status for caller to use.
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        available_size: egui::Vec2,
    ) {
        let phase = self.stt.phase.clone();

        // Status header
        ui.horizontal(|ui| {
            let (status_text, status_col) = match &phase {
                SttPhase::Loading => ("● LOADING MODEL", ACCENT_YELLOW),
                SttPhase::Ready => ("● READY", ACCENT_GREEN),
                SttPhase::Listening => ("● LISTENING", ACCENT_RED),
                SttPhase::Done => ("✓ DONE", ACCENT_GREEN),
                SttPhase::Failed(_) => ("✗ ERROR", ACCENT_RED),
            };
            ui.label(
                egui::RichText::new(status_text)
                    .color(status_col)
                    .size(FONT_BODY)
                    .strong(),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let m = self.stt.metrics_text();
                let mcol = match &phase {
                    SttPhase::Listening => ACCENT_YELLOW,
                    SttPhase::Done => ACCENT_GREEN,
                    SttPhase::Failed(_) => ACCENT_RED,
                    SttPhase::Loading => ACCENT_YELLOW,
                    _ => MUTED,
                };
                ui.label(egui::RichText::new(&m).color(mcol).size(FONT_SMALL).monospace());
            });
        });

        ui.add_space(4.0);

        // Text area
        let metrics_h = 40.0;
        let text_h = (available_size.y - metrics_h - 4.0).max(120.0);

        // Get engine's current live output
        let engine_text = {
            let st = self.stt.state.lock().unwrap();
            st.full_text()
        };

        frame_panel().show(ui, |ui| {
            ui.set_height(text_h);
            ui.set_max_height(text_h);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let listening = phase == SttPhase::Listening;
                if listening && !self.user_scrolled && self.max_scroll > 0.0 {
                    self.scroll = self.max_scroll;
                }
                let sa = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_offset(egui::vec2(0.0, self.scroll));
                let out = sa.show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        let has_buffer = !self.text_buffer.is_empty();
                        let has_engine = !engine_text.is_empty();

                        if !has_buffer && !has_engine {
                            let hint = match &phase {
                                SttPhase::Loading => "Loading model… (~40 s)",
                                SttPhase::Listening => "Listening… speak now",
                                SttPhase::Ready => "Press A to start recording",
                                SttPhase::Done => "Press A to record more",
                                SttPhase::Failed(e) => e,
                            };
                            ui.label(egui::RichText::new(hint).color(MUTED).size(FONT_BODY));
                        } else {
                            // Render as one flowing text: buffer (white) + engine (yellow if listening)
                            let mut job = egui::text::LayoutJob::default();
                            job.wrap = egui::text::TextWrapping::wrap_at_width(
                                ui.available_width().max(1.0),
                            );
                            let font = egui::FontId::proportional(FONT_TEXT_INPUT);

                            if has_buffer {
                                job.append(
                                    &self.text_buffer,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: font.clone(),
                                        color: WHITE,
                                        ..Default::default()
                                    },
                                );
                            }
                            if has_engine {
                                // Separator space if both have content
                                if has_buffer {
                                    job.append(" ", 0.0, egui::TextFormat {
                                        font_id: font.clone(),
                                        color: WHITE,
                                        ..Default::default()
                                    });
                                }
                                let pcol = if listening { ACCENT_YELLOW } else { WHITE };
                                job.append(
                                    &engine_text,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: font,
                                        color: pcol,
                                        ..Default::default()
                                    },
                                );
                            }
                            ui.label(job);
                        }
                    });
                });
                let vp_h = out.inner_rect.height();
                let content_h = out.content_size.y;
                self.max_scroll = (content_h - vp_h).max(0.0);
                if self.scroll > self.max_scroll {
                    self.scroll = self.max_scroll;
                }
                if self.scroll >= self.max_scroll - 0.5 {
                    self.user_scrolled = false;
                }
            });
        });

        ui.add_space(6.0);

        // Button hints
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(
                egui::RichText::new("A:Start/Stop  Y:Clear  ⇅:Scroll")
                    .color(MUTED)
                    .size(FONT_MICRO),
            );
        });
    }
}
