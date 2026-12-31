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

pub(super) fn click_on(ctx: &Context, app: &mut Texterm, size: egui::Vec2, label: &str) {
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
    for expected in ["Zé", "main.tex ·", "Erro de digitação.", "1 of 1"] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Accept");
    let expected = "O resutado da ação é claro 🙂.\r\nO resultado final.\r\n";
    assert_eq!(
        app.active().rope().to_string(),
        expected,
        "only the one that was selected"
    );
    assert!(!file.exists() && !root.join("suggestions").exists());

    // A file from outside cannot point outside: there is only its text, to reject.
    let outside =
        crate::suggestions::Suggestion::new("../x.tex".into(), "Eva", "a", 0..1, "b".into());
    app.compare_suggestion(outside);
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(said.contains("../x.tex is not a document"), "{said}");
    click_on(&ctx, &mut app, size, "Accept");
    assert_eq!(app.active().rope().to_string(), expected);
    click_on(&ctx, &mut app, size, "Skip");
    assert!(app.diffs.views.is_empty());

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

/// The name of the computer appears nowhere: without one in the settings, a window asks.
#[test]
fn a_suggestion_and_a_session_ask_for_a_name_first() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::write(root.join("main.tex"), "Ação 🙂.\n").unwrap();
    let (ctx, mut app) = bare_app(Config::default());
    let size = vec2(1100., 700.);
    app.home = None;
    app.open_folder(root.clone(), false);
    assert!(app.open_project_file(root.join("main.tex")));
    app.suggest();
    assert!(app.suggesting.is_none());
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(said.contains("Display name"), "{said}");
    // Without a letter it is not a name.
    app.naming.as_mut().unwrap().name = "🙂 ".into();
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Continue");
    assert!(app.naming.is_some());
    app.naming.as_mut().unwrap().name = " Zé ".into();
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Continue");
    assert_eq!(app.config.display_name, "Zé");
    assert!(app.naming.is_none() && app.suggesting.is_some());

    app.suggesting = None;
    app.join_session(ui::collaboration::Dialog::Join);
    assert!(app.collaboration.dialog.is_some() && app.collaboration.name == "Zé");
    app.collaboration.dialog = None;
    app.config.display_name.clear();
    app.join_session(ui::collaboration::Dialog::Join);
    assert!(app.naming.take().is_some() && app.collaboration.dialog.is_none());
    app.start_session(&ctx);
    assert!(app.naming.is_some() && !app.collaboration.running());
}

/// What others suggested is told once, by name, and is answered one after the other in the
/// comparison.
#[test]
fn the_suggestions_of_others_are_told_and_reviewed_in_the_comparison() {
    use crate::suggestions::Suggestion;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let text = "um dois três quatro 🙂\n";
    fs::write(root.join("main.tex"), text).unwrap();
    let make = |author: &str, word: &str, after: &str| {
        let at = text.find(word).unwrap();
        let range = at..at + word.len();
        let mut made = Suggestion::new("main.tex".into(), author, text, range, after.into());
        made.reason = format!("Motivo de {author}");
        crate::suggestions::add(&root, made).unwrap();
    };
    make("Zé", "um", "1");
    let (ctx, mut app) = bare_app(Config {
        display_name: "Zé".into(),
        ..Default::default()
    });
    let size = vec2(1400., 900.);
    app.home = None;
    app.open_folder(root.clone(), false);
    app.open_project_file(root.join("main.tex"));
    draw(&ctx, &mut app, size, vec![]);
    assert!(app.told.notice.is_none(), "the own one is no news");

    make("Bia", "três", "3");
    make("Ana", "dois", "2");
    app.project.refresh().unwrap();
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(
        said.contains("2 suggestions wait, from Ana and Bia."),
        "{said}"
    );
    click_on(&ctx, &mut app, size, "Review suggestions");
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    for expected in ["Motivo de Ana", "main.tex", "1 of 3", "Reject", "Skip"] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    assert!(!said.contains("suggestions wait"), "{said}");
    click_on(&ctx, &mut app, size, "Accept");
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(
        said.contains("Motivo de Bia") && said.contains("1 of 2"),
        "{said}"
    );
    // An edit under the comparison makes it again.
    app.buffers[0].replace(0..0, "ç ");
    draw(&ctx, &mut app, size, vec![]);
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Reject");
    assert_eq!(app.active().rope().to_string(), "ç um 2 três quatro 🙂\n");
    draw(&ctx, &mut app, size, vec![]);
    let said = draw(&ctx, &mut app, size, vec![]);
    assert!(said.contains("Motivo de Zé"), "{said}");
    draw(&ctx, &mut app, size, vec![]);
    click_on(&ctx, &mut app, size, "Accept");
    assert_eq!(app.active().rope().to_string(), "ç 1 2 três quatro 🙂\n");
    assert!(app.diffs.views.is_empty() && !root.join("suggestions").exists());

    // In a session it is a thread of the margin, which closes.
    app.buffers[0].seed_shared_text("main").unwrap();
    let id = app.buffers[0]
        .create_review_as(2..3, "Motivo", "Ana")
        .unwrap();
    app.buffers[0].suggest_review(&id, "um", "Ana").unwrap();
    // Without a session running, the next frame would take the threads away.
    let own = app.waiting().all.remove(0);
    app.review(own);
    assert!(app.diffs.views[0].about.is_some());
    app.refuse_suggestion();
    assert!(app.active().reviews()[0].resolved && app.diffs.views.is_empty());
}

/// `1 of 3` opens the list, which jumps and tells the files that nobody can read. What lost
/// its words opens too, and can only be rejected; what is skipped goes on waiting.
#[test]
fn the_place_of_a_suggestion_opens_the_list_of_all() {
    use crate::suggestions::Suggestion;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let text = "um ação três 🙂\n";
    fs::write(root.join("main.tex"), text).unwrap();
    for (author, word) in [("Ana", "um"), ("Bia", "ação"), ("Caio", "três")] {
        let at = text.find(word).unwrap();
        let range = at..at + word.len();
        let mut made = Suggestion::new("main.tex".into(), author, text, range, "é".into());
        made.reason = format!("Motivo de {author}");
        crate::suggestions::add(&root, made).unwrap();
    }
    fs::write(root.join("suggestions/eva.toml"), "not toml [").unwrap();
    let (ctx, mut app) = bare_app(Config::default());
    let size = vec2(1400., 900.);
    app.home = None;
    app.open_folder(root.clone(), false);
    app.open_project_file(root.join("main.tex"));
    app.buffers[0].replace(3..7, "x");
    let seen = |app: &mut Texterm| {
        draw(&ctx, app, size, vec![]);
        draw(&ctx, app, size, vec![])
    };
    app.open_suggestions();
    assert!(seen(&mut app).contains("Motivo de Ana"));
    click_on(&ctx, &mut app, size, "1 of 3 (!)");
    let said = seen(&mut app);
    for expected in ["2. Bia · main.tex", "eva.toml could not be read."] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    click_on(&ctx, &mut app, size, "2. Bia · main.tex");
    let said = seen(&mut app);
    assert!(said.contains("no longer in the document"), "{said}");
    click_on(&ctx, &mut app, size, "Accept");
    assert_eq!(app.active().rope().to_string(), "um x três 🙂\n");
    click_on(&ctx, &mut app, size, "Reject");
    let said = seen(&mut app);
    assert!(
        said.contains("Motivo de Caio") && said.contains("2 of 2 (!)"),
        "{said}"
    );
    click_on(&ctx, &mut app, size, "Previous");
    assert!(seen(&mut app).contains("Motivo de Ana"));
    click_on(&ctx, &mut app, size, "Skip");
    assert!(seen(&mut app).contains("Motivo de Caio"));
    click_on(&ctx, &mut app, size, "Skip");
    assert!(app.diffs.views.is_empty() && app.waiting().all.len() == 2);

    fs::remove_file(root.join("suggestions/ana.toml")).unwrap();
    fs::remove_file(root.join("suggestions/caio.toml")).unwrap();
    app.open_suggestions();
    assert!(
        app.notices
            .take()
            .unwrap()
            .contains("eva.toml could not be read.")
    );
}
