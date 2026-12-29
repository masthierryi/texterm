//! From a problem to a correction, with an AI that answers from a script.
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    time::Duration,
};

/// Serves one answer in the format of OpenAI and tells what was asked.
fn answers(content: &str) -> (String, std::sync::mpsc::Receiver<String>) {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", server.local_addr().unwrap());
    let piece = serde_json::json!({"choices": [{"delta": {"content": content}}]});
    let body = format!("data: {piece}\n\ndata: [DONE]\n\n");
    let (tell, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(server.accept().unwrap().0);
        let mut size = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(length) = line.to_lowercase().strip_prefix("content-length:") {
                size = length.trim().parse().unwrap();
            }
            if line.trim().is_empty() {
                break;
            }
        }
        let mut request = vec![0; size];
        reader.read_exact(&mut request).unwrap();
        let _ = tell.send(String::from_utf8(request).unwrap());
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n";
        write!(
            reader.get_mut(),
            "{head}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    (address, asked)
}

fn click_on(ctx: &Context, app: &mut Texterm, size: egui::Vec2, label: &str) {
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    input.focused = true;
    let mut frame = eframe::Frame::_new_kittest();
    let mut out = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
    out.textures_delta.clear();
    let place = out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text().trim() == label => {
            Some(text.pos + text.galley.size() * 0.5)
        }
        _ => None,
    });
    let pos = place.unwrap_or_else(|| panic!("no {label} on the screen"));
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(ctx, app, size, vec![Event::PointerMoved(pos)]);
    draw(ctx, app, size, vec![button(true)]);
    draw(ctx, app, size, vec![button(false)]);
}

#[test]
fn a_correction_is_written_only_after_it_is_accepted() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    let lines: Vec<String> = (1..=60).map(|i| format!("Linha {i}, ação 🙂.")).collect();
    let mut lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    lines[39] = r"Um \emhp{erro} de quem cita @book.bib.";
    let text = lines.join("\r\n") + "\r\n";
    fs::write(&main, &text).unwrap();
    // Lines 20 to 50, as asked, with one of them corrected.
    let mut corrected = lines[19..50].to_vec();
    corrected[20] = r"Um \emph{erro} de quem cita @book.bib.";
    let answer = format!(
        "O comando é outro.\n\n```latex\n{}\n```\n",
        corrected.join("\n")
    );
    let (address, asked) = answers(&answer);

    let config = Config {
        ai_base_url: address,
        modules: Modules::ALL,
        ..Default::default()
    };
    let (ctx, mut app) = bare_app(config);
    let size = vec2(1600., 1000.);
    app.home = None;
    assert!(app.open_project_file(main.clone()));
    let problem = Diagnostic {
        path: Some(main.clone()),
        line: 40,
        column: 4,
        warning: false,
        message: r"Undefined control sequence: \emhp".into(),
        compiler: true,
        length: 5,
        package: None,
    };
    app.explain_problem(&problem, &ctx);
    let request = asked.recv_timeout(Duration::from_secs(20)).unwrap();
    let request: serde_json::Value = serde_json::from_str(&request).unwrap();
    let request = request["messages"][0]["content"].as_str().unwrap();
    assert!(
        request.contains(r"\emhp") && request.contains("lines 20 to 50"),
        "{request}"
    );
    assert!(request.contains("Linha 20,") && request.contains("Linha 50,"));
    assert!(!request.contains("Linha 19,") && !request.contains("Linha 51,"));

    let mut said = String::new();
    for _ in 0..400 {
        said = draw(&ctx, &mut app, size, vec![]);
        if said.contains("Review correction") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(said.contains("O comando é outro."), "{said}");
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Review correction");
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(
        said.contains("Δ Suggestion") && said.contains("Accept"),
        "{said}"
    );
    assert_eq!(
        app.active().rope().to_string(),
        text,
        "nothing changes by itself"
    );

    // Something typed meanwhile: the comparison is of another text.
    app.buffers[0].replace(0..0, "Novo. ");
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Accept");
    assert!(app.active().rope().to_string().contains(r"\emhp"));

    app.buffers[0].undo();
    draw(&ctx, &mut app, size, vec![]);
    let changes = app.buffers[0].trace_mutations();
    click_on(&ctx, &mut app, size, "Accept");
    let expected = text.replace(r"\emhp", r"\emph");
    assert_eq!(app.active().rope().to_string(), expected);
    let (.., range, written) = changes.try_recv().unwrap();
    assert_eq!(
        (range.len(), written.as_str()),
        (2, "ph"),
        "only what changed"
    );
    assert!(app.diffs.views.is_empty());
    app.buffers[0].undo();
    assert_eq!(app.active().rope().to_string(), text);
    assert_eq!(
        fs::read_to_string(&main).unwrap(),
        text,
        "and nothing is saved"
    );
}

/// Someone suggests, the file travels with the project, and only accepting changes the
/// document. In a session the same window makes a thread of the margin.
#[test]
fn a_suggestion_waits_in_a_file_until_it_is_accepted() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.tex");
    let text = "O resutado da ação é claro 🙂.\r\nO resutado final.\r\n";
    fs::write(&main, text).unwrap();
    let config = Config {
        display_name: "Zé".into(),
        ..Default::default()
    };
    let (ctx, mut app) = bare_app(config);
    let size = vec2(1400., 900.);
    app.home = None;
    app.open_folder(root.clone(), false);
    assert!(app.open_project_file(main.clone()));
    let at = text
        .chars()
        .collect::<String>()
        .find("O resutado final")
        .unwrap();
    let at = app.active().rope().byte_to_char(at) + 2;
    app.buffers[0].move_to(at, false);
    app.buffers[0].move_to(at + "resutado".len(), true);
    app.suggest();
    let mut writing = app.suggesting.take().unwrap();
    writing.write("resultado", "Erro de digitação.");
    app.send_suggestion(writing).unwrap();
    assert!(app.notices.take().unwrap().contains("suggestions"));
    assert_eq!(
        app.active().rope().to_string(),
        text,
        "the document is clean"
    );
    let file = root.join("suggestions/ze.toml");
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("Erro de digitação.")
    );

    app.open_suggestions();
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(said.contains("Zé") && said.contains("main.tex ·"), "{said}");
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Compare");
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Accept");
    let expected = "O resutado da ação é claro 🙂.\r\nO resultado final.\r\n";
    assert_eq!(
        app.active().rope().to_string(),
        expected,
        "only the one that was selected"
    );
    assert!(!file.exists() && !root.join("suggestions").exists());

    // A file from outside cannot point outside.
    let outside =
        crate::suggestions::Suggestion::new("../x.tex".into(), "Eva", "a", 0..1, "b".into());
    app.compare_suggestion(outside);
    assert!(app.notices.take().unwrap().contains("not a document"));

    app.buffers[0].seed_shared_text("main").unwrap();
    app.buffers[0].move_to(2, false);
    app.buffers[0].move_to(10, true);
    app.suggest();
    let mut writing = app.suggesting.take().unwrap();
    writing.write("resultado", "");
    app.send_suggestion(writing).unwrap();
    let thread = app.active().reviews().remove(0);
    assert_eq!(
        (thread.span, thread.suggestion.as_deref()),
        (Some(2..10), Some("resultado"))
    );
    app.buffers[0].replace(0..0, "Ei. ");
    app.buffers[0].accept_review(&thread.id).unwrap();
    assert!(
        app.active()
            .rope()
            .to_string()
            .starts_with("Ei. O resultado da ação")
    );
    assert!(app.active().reviews()[0].resolved);
}
