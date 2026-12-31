use super::*;
use crate::modules::Modules;
use egui::{Event, Pos2, Rect, vec2};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

fn click(pos: Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Default::default(),
    };
    vec![Event::PointerMoved(pos), button(true), button(false)]
}

fn draw(
    ctx: &egui::Context,
    panel: &mut Panel,
    c: &Config,
    width: f32,
    events: Vec<Event>,
    label: &str,
) -> Pos2 {
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        },
        |ui| {
            ui.set_width(width);
            ui.set_max_height(490.);
            panel.show(
                ui,
                c,
                &Strings::default(),
                &Project::default(),
                &DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂"),
            );
        },
    );
    out.textures_delta.clear();
    out.shapes
        .iter()
        .find_map(|shape| {
            if let egui::Shape::Text(t) = &shape.shape
                && t.galley.text().contains(label)
            {
                let center = t.pos + t.galley.size() * 0.5;
                assert!(
                    shape.clip_rect.contains(center) && center.x <= width + 10. && center.y <= 500.,
                    "{label} at {center:?}, clip {:?}",
                    shape.clip_rect
                );
                Some(center)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("Missing {label} at width {width}"))
}

#[test]
fn chat_tab_has_an_embedded_close_marker() {
    let c = Config {
        ui_style: "tui".into(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
    let mut panel = Panel::default();
    panel.new_tab(&c, &Strings::default());
    let mut out = ctx.run_ui(Default::default(), |ui| {
        ui.set_width(400.);
        ui.set_max_height(450.);
        panel.show(
            ui,
            &c,
            &Strings::default(),
            &Project::default(),
            &DocumentBuffer::new(None, BufferKind::Document, ""),
        );
    });
    out.textures_delta.clear();
    assert!(out.shapes.iter().any(
        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()=="x" && t.pos.y < 45.)
    ));
}

#[test]
fn inline_pill_changes_real_setting_in_both_styles() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: style.into(),
            modules: Modules::default().with(Module::Ai, true),
            ghost_text_enabled: false,
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
        let mut panel = Panel::default();
        draw(
            &ctx,
            &mut panel,
            &c,
            202.,
            vec![],
            "Questions about the project",
        );
        // The menu of the conversation opens by the button, which in the graphical style
        // is an icon.
        draw(&ctx, &mut panel, &c, 202., vec![], "Send");
        let more = ctx.read_response(ctx.data(|d| d.get_temp("chat_more".into())).unwrap());
        let more = more.unwrap().rect.center();
        draw(&ctx, &mut panel, &c, 202., click(more), "Send");
        let label = "Inline completion";
        let pos = draw(&ctx, &mut panel, &c, 410., vec![], label);
        draw(&ctx, &mut panel, &c, 410., click(pos), "Send");
        let changed = panel.config_change(&c).unwrap();
        assert!(changed.ghost_text_enabled);
        assert!(panel.config_change(&changed).is_none());
    }
}

#[test]
fn stop_stream_restores_draft_and_rejects_late_answer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let c = Config {
        modules: Modules::default().with(Module::Ai, true),
        ai_include_active_context: false,
        ai_base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
        ..Default::default()
    };
    let (finish, wait) = mpsc::channel();
    let ctx = egui::Context::default();
    let mut panel = Panel::default();
    let s = Strings::default();
    panel.new_tab(&c, &s);
    panel.tabs[0].draft.prompt = "ç ã é 🙂".into();
    let send = draw(&ctx, &mut panel, &c, 410., vec![], "Send");
    draw(&ctx, &mut panel, &c, 410., click(send), "Send");
    assert!(panel.tabs[0].draft.pending.is_some());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&socket);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(reader.read_line(&mut headers).unwrap() > 0);
        }
        let size = headers
            .to_lowercase()
            .lines()
            .find_map(|l| l.strip_prefix("content-length: "))
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let mut body = vec![0; size];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["stream"],
            true
        );
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n").unwrap();
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        let _ = socket.write_all(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\ndata: [DONE]\n\n",
        );
    });
    for _ in 0..500 {
        panel.poll(&s);
        if !panel.tabs[0]
            .draft
            .pending
            .as_ref()
            .unwrap()
            .partial
            .is_empty()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        panel.tabs[0].draft.pending.as_ref().unwrap().partial,
        "partial"
    );
    let stop = draw(&ctx, &mut panel, &c, 410., vec![], "Stop");
    draw(&ctx, &mut panel, &c, 410., click(stop), "Stop");
    finish.send(()).unwrap();
    server.join().unwrap();
    panel.poll(&s);
    assert!(panel.tabs[0].history.messages.is_empty());
    assert!(panel.tabs[0].draft.pending.is_none());
    assert_eq!(panel.draft(), "ç ã é 🙂");
    draw(&ctx, &mut panel, &c, 410., vec![], "Send");
}

#[test]
fn remove_context_files_preserves_other_mentions_and_unicode() {
    let mut prompt = "ç ã é 🙂 @\"texto ã.tex\" @a.tex, @b.tex".to_owned();
    ai::detach(&mut prompt, "texto ã.tex");
    ai::detach(&mut prompt, "a.tex");
    assert_eq!(ai::mentions(&prompt), ["b.tex"]);
    assert_eq!(prompt, "ç ã é 🙂  , @b.tex");
}

#[test]
fn only_the_names_that_are_files_become_chips() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("dados.csv"), "1,2").unwrap();
    let ctx = egui::Context::default();
    let mut draft = Draft {
        prompt: "Why does @article{silva fail, @dados.csv 🙂 @main.tex".into(),
        files: vec!["figure.svg".into()],
        ..Default::default()
    };
    assert_eq!(draft.attached(), ["main.tex", "figure.svg"]);
    for _ in 0..500 {
        let names = ai::candidates(&draft.prompt, &draft.files);
        draft.estimate.update(&ctx, Some(folder.path()), names);
        if !draft.estimate.found.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(draft.attached(), ["dados.csv", "main.tex", "figure.svg"]);
    draft.prompt = "nothing".into();
    assert_eq!(draft.attached(), ["figure.svg"]);
}

#[test]
fn a_name_that_is_not_a_file_has_no_chip_in_any_style() {
    for style in crate::ui::styles::names() {
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: style.clone(),
            modules: Modules::default().with(Module::Ai, true),
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
        let mut panel = Panel::default();
        panel.new_tab(&c, &Strings::default());
        panel.tabs[0].draft.prompt = "@article{silva @main.tex".into();
        let asked = Message::new("user", "@fig:one @other.tex".into());
        panel.tabs[0].history.messages.push(asked);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(400.);
            ui.set_max_height(490.);
            panel.show(
                ui,
                &c,
                &Strings::default(),
                &Project::default(),
                &DocumentBuffer::new(None, BufferKind::Document, ""),
            );
        });
        out.textures_delta.clear();
        let shows = |start: &str| {
            out.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text().trim_start_matches('[').starts_with(start))
            })
        };
        assert!(shows("main.tex") && shows("other.tex"), "{style}");
        assert!(!shows("article") && !shows("fig:one"), "{style}");
    }
}

#[test]
fn picked_file_attaches_once_without_persisting_body() {
    let folder = tempfile::tempdir().unwrap();
    let file = "ç ã é 🙂.tex";
    std::fs::write(folder.path().join(file), "private text").unwrap();
    let mut user = Message::new("user", "explain".into());
    user.files.push(file.into());
    let saved = serde_json::to_string(&user).unwrap();
    let mut request = user.clone();
    let format = crate::format::Format::Latex;
    ai::attach(
        Some(folder.path()),
        &mut request,
        &Strings::default(),
        format,
    )
    .unwrap();
    assert_eq!(request.content, format!("explain\n\n@{file}\nprivate text"));
    assert!(!saved.contains("private text"));
    assert_eq!(
        ai::attachments(&format!("@\"{file}\""), &user.files),
        [file]
    );
}

#[test]
fn clear_history_requires_confirmation_and_preserves_unsubmitted_prompt() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: "tui".into(),
        modules: Modules::default().with(Module::Ai, true),
        ..Default::default()
    };
    let mut panel = Panel {
        open: true,
        ..Default::default()
    };
    panel.new_tab(&c, &Strings::default());
    panel.tabs[0]
        .history
        .messages
        .push(Message::new("user", "hello".into()));
    panel.tabs[0].draft.prompt = "ç ã é 🙂".into();
    let pos = draw(&ctx, &mut panel, &c, 410., vec![], "...");
    draw(&ctx, &mut panel, &c, 410., click(pos), "...");
    let pos = draw(&ctx, &mut panel, &c, 410., vec![], "Clear History");
    draw(&ctx, &mut panel, &c, 410., click(pos), "...");
    assert!(panel.confirming_clear());
    assert_eq!(panel.tabs[0].history.messages.len(), 1);
    let confirm = draw(&ctx, &mut panel, &c, 410., vec![], "[Clear History]");
    draw(
        &ctx,
        &mut panel,
        &c,
        410.,
        click(confirm),
        "[Clear History]",
    );
    assert!(!panel.confirming_clear());
    assert!(panel.tabs[0].history.messages.is_empty());
    assert_eq!(panel.draft(), "ç ã é 🙂");
}

#[test]
fn context_selection_and_clamped_lines() {
    for eol in ["\n", "\r\n"] {
        let source = (0..100)
            .map(|i| format!("ç ã é 🙂 {i}"))
            .collect::<Vec<_>>()
            .join(eol);
        let mut b = DocumentBuffer::new(None, BufferKind::Document, &source);
        for (cursor, first, last) in [(0, 0, 20), (52, 12, 72), (99, 59, 99)] {
            b.move_to(b.rope().line_to_char(cursor) + 2, false);
            let range = context_span(&b, true).unwrap();
            assert_eq!(
                range,
                b.rope().line_to_char(first)..b.rope().line_to_char(last + 1)
            );
            assert_eq!(
                request::context_label(&b, &range),
                format!("context L{}-L{}", first + 1, last + 1)
            );
        }
        b.move_to(b.rope().line_to_char(5) + 2, false);
        b.move_to(b.rope().line_to_char(7), true);
        let range = context_span(&b, true).unwrap();
        assert_eq!(request::context_label(&b, &range), "context L6-L7");
        assert_eq!(
            b.rope().slice(range).to_string(),
            format!("ã é 🙂 5{eol}ç ã é 🙂 6{eol}")
        );
        assert_eq!(context_span(&b, false), None);
    }
}
