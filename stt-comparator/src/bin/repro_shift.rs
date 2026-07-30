// Repro for the "text shifts left after long unbreakable word" bug.
//
// Mirrors draw_session_view structure exactly:
//   CentralPanel(margin) → manual border → child ui(max_rect=content_rect)
//   → ScrollArea::vertical().auto_shrink([false,false])
//   → with_layout(top_down LEFT) + set_width(wrap_width)
//   → messages: LayoutJob paragraphs, User horizontal_wrapped message with
//     a LONG UNBREAKABLE PATH, code block.
//
// Prints ui.max_rect / galley pos / scroll state to stdout each N frames.

use eframe::egui;

const LONG_PATH: &str = "/Users/olegkolokolov/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/epaint-0.29.1/src/text/fonts.rs:631:40:";

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "repro-shift",
        opts,
        Box::new(|_cc| Ok(Box::new(ReproApp { frame: 0, logged: false }))),
    )
}

struct ReproApp {
    frame: u32,
    logged: bool,
}

impl eframe::App for ReproApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        let do_log = !self.logged && self.frame == 30;
        if do_log {
            self.logged = true;
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(18, 20, 28))
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 10.0,
                        bottom: 8.0,
                    }),
            )
            .show(ctx, |ui| {
                let avail_w = ui.available_width().max(0.0);
                let avail_h = ui.available_height().max(0.0);
                let pad = 6.0;

                let border_rect = egui::Rect::from_min_size(
                    egui::pos2(ui.cursor().min.x, ui.cursor().min.y),
                    egui::vec2(avail_w, avail_h - 20.0),
                );
                ui.painter().rect_stroke(
                    border_rect,
                    8.0,
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(96, 220, 250)),
                );
                let content_rect = egui::Rect::from_min_max(
                    egui::pos2(border_rect.min.x + pad, border_rect.min.y + pad),
                    egui::pos2(border_rect.max.x - pad, border_rect.max.y - pad),
                );

                let wrap_width = content_rect.width().max(0.0);
                if do_log {
                    println!("=== FRAME 30 ===");
                    println!("content_rect = {content_rect:?}");
                    println!("wrap_width   = {wrap_width}");
                }

                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(content_rect),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .vertical_scroll_offset(150.0) // simulate scrolled state
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        ui.set_width(wrap_width);
                                        if do_log {
                                            println!(
                                                "scroll inner max_rect = {:?}",
                                                ui.max_rect()
                                            );
                                        }

                                        // ── msg 1: assistant paragraph (LayoutJob) ──
                                        let para1 = "Отлично! Теперь всё понятно: все шрифты имеют Cyrillic lowercase glyphs, но визуальный стиль = UPPERCASE. Это свойство шрифта, не баг. Если хочется видеть кейс — нужен шрифт типа Noto Sans / Inter с полным Cyrillic-кейсом. Для текущего ретро-стиля цвет работает как лучший способ дифференциации.".repeat(2);
                                        let job = paragraph_job(&para1, wrap_width);
                                        let r = ui.label(job);
                                        if do_log {
                                            println!("[para1] rect = {:?}", r.rect);
                                        }

                                        // ── msg 2: USER message via horizontal_wrapped ──
                                        let user_text = format!(
                                            "согласен пусть italic заменяется цветовой вариацией, а вместо bold можно использовать homevideo bold но правда надо исправить ошибку runtime связанную с его использованием в приложении- кажется мы забыли прописать путь к этому шрифту: thread 'main' (7984121) panicked at {} FontFamily::Name(\"home_video_bold\") is not bound to any fonts",
                                            LONG_PATH
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("❯ ").size(14.0).strong());
                                            let r = ui.label(
                                                egui::RichText::new(&user_text).size(14.0),
                                            );
                                            if do_log {
                                                println!("[user ] rect = {:?}", r.rect);
                                                println!("[user ] max_rect = {:?}", ui.max_rect());
                                            }
                                        });

                                        // ── msg 2b: same user text as LayoutJob (the fix) ──
                                        let r = ui.label(paragraph_job(&format!("❯ {}", user_text), wrap_width));
                                        if do_log {
                                            println!("[userJ] rect = {:?}", r.rect);
                                        }

                                        // ── msg 3: assistant paragraph (LayoutJob) ──
                                        let para3 = "Правильно — `FontFamily::Name(\"home_video_bold\")` ищет семейство с таким именем, а я добавил его только в `Proportional`. Нужно зарегистрировать его как отдельное семейство, иначе egui возьмёт первый подходящий шрифт из Proportional (regular) и bold будет синтезироваться вместо реального.";
                                        let job = paragraph_job(para3, wrap_width);
                                        let r = ui.label(job);
                                        if do_log {
                                            println!("[para3] rect = {:?}", r.rect);
                                        }

                                        // ── msg 4: code block ──
                                        let code = "51:     let bold_primary = theme::ACTIVE_FONT.bold_name();\n57:         bold_primary, homevideo_bold_bytes.len());\n66:         .insert(bold_primary.into(), egui::FontData::from_static(homevideo_bold_bytes));";
                                        let code_frame = egui::Frame::default()
                                            .fill(egui::Color32::from_rgb(28, 32, 44))
                                            .inner_margin(egui::Margin::same(6.0));
                                        code_frame.show(ui, |ui| {
                                            let r = ui.label(
                                                egui::RichText::new(code).monospace().size(11.0),
                                            );
                                            if do_log {
                                                println!("[code ] rect = {:?}", r.rect);
                                            }
                                        });

                                        // filler so scroll matters
                                        for i in 0..30 {
                                            ui.label(format!("filler line {i}"));
                                        }
                                    },
                                );
                            })
                    },
                );
            });

        ctx.request_repaint();
    }
}

fn paragraph_job(text: &str, wrap_width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.text = text.to_string();
    job.sections = vec![egui::text::LayoutSection {
        leading_space: 0.0,
        byte_range: 0..text.len(),
        format: egui::text::TextFormat {
            font_id: egui::FontId::new(14.0, egui::FontFamily::Proportional),
            color: egui::Color32::WHITE,
            ..Default::default()
        },
    }];
    job.wrap = egui::text::TextWrapping {
        max_width: wrap_width,
        break_anywhere: true,
        overflow_character: Some('…'),
        max_rows: usize::MAX,
    };
    job
}
