//! How much a frame costs, from the key to the drawing ready for the graphics card.
//!
//! The idea: the whole program without a window, with a large document, and one letter
//! for each frame in its middle. The graphics card and the screen stay out: it is what
//! the program can improve. At 60 frames per second there are 16.7 ms for everything.
//!
//! `cargo test --release frame_speed -- --ignored --nocapture`; with `LETTER_LIMIT_MS`,
//! it also fails when a letter takes longer.
use super::*;
use crate::config::PageView;
use std::time::{Duration, Instant};

fn median(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    (times[times.len() / 2], times[times.len() * 99 / 100])
}

#[test]
#[ignore = "measures"]
fn frame_speed() {
    let chapter = concat!(
        include_str!("../../../examples/thesis_benchmark/chapters/intro.tex"),
        include_str!("../../../examples/thesis_benchmark/chapters/theory.tex"),
        include_str!("../../../examples/thesis_benchmark/chapters/results.tex"),
    );
    let size = vec2(1440., 900.);
    println!("| Lines | Mode | Letter, median | Letter, 99% | Idle frame | Scroll, 99% |");
    println!("| ---: | --- | ---: | ---: | ---: | ---: |");
    for copies in [10, 300] {
        let text = chapter.repeat(copies);
        for (mode, fast, page) in [
            ("Code", false, PageView::Off),
            ("Fast", true, PageView::Off),
            ("Page beside", true, PageView::Beside),
        ] {
            let (ctx, mut app) = bare_app(Config {
                inline_preview: fast,
                page_view: page,
                ..Default::default()
            });
            app.home = None;
            app.buffers[0].replace(0..0, &text);
            let lines = app.active().rope().len_lines();
            let middle = app.active().rope().line_to_char(lines / 2);
            app.buffers[0].move_to(middle, false);
            app.reveal_cursor = true;
            for _ in 0..20 {
                draw(&ctx, &mut app, size, vec![]);
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut frame = |events: Vec<Event>| {
                let start = Instant::now();
                draw(&ctx, &mut app, size, events);
                start.elapsed()
            };
            let typed = (0..300).map(|i| {
                let letter = if i % 6 == 5 { " " } else { "a" };
                frame(vec![Event::Text(letter.into())])
            });
            let typed = median(typed.collect());
            let idle = median((0..100).map(|_| frame(vec![])).collect());
            let at = pos2(700., 500.);
            let wheel = |i: i32| Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., if i % 100 < 50 { -5. } else { 5. }),
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            };
            let scrolled = (0..300).map(|i| frame(vec![Event::PointerMoved(at), wheel(i)]));
            let scrolled = median(scrolled.collect());
            println!(
                "| {lines} | {mode} | {:.2} ms | {:.2} ms | {:.2} ms | {:.2} ms |",
                typed.0.as_secs_f64() * 1e3,
                typed.1.as_secs_f64() * 1e3,
                idle.0.as_secs_f64() * 1e3,
                scrolled.1.as_secs_f64() * 1e3,
            );
            if let Ok(limit) = std::env::var("LETTER_LIMIT_MS") {
                let limit = Duration::from_millis(limit.parse().unwrap());
                assert!(typed.0 < limit, "{mode}, {lines} lines: {:?}", typed.0);
            }
        }
    }
}
