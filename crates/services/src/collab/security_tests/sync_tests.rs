use super::*;
use crate::collab::sync::ClientFile;
use crate::editor::buffer::{BufferKind, DocumentBuffer};

struct Peer {
    socket: Client,
    file: ClientFile,
    tab: DocumentBuffer,
}

#[test]
fn reviewed_tex_is_byte_identical_and_compiles() -> io::Result<()> {
    let source =
        "\\documentclass{article}\r\n\\begin{document}\r\n\\c{c}\\~ao\r\n\\end{document}\r\n";
    let mut shared = crate::collab::sync::Shared::seed("main", source.as_bytes())?;
    shared
        .buffer
        .create_review_as(0..5, r"\undefinedcommand{😀}", "Host")
        .unwrap();
    let bytes = shared.bytes();
    assert_eq!(bytes, source.as_bytes());
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("main.tex"), bytes)?;
    let result = std::process::Command::new("pdflatex")
        .current_dir(dir.path())
        .args([
            "-no-shell-escape",
            "-halt-on-error",
            "-interaction=nonstopmode",
            "main.tex",
        ])
        .output();
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => eprintln!("pdfLaTeX unavailable"),
        other => assert!(other?.status.success()),
    }
    Ok(())
}
async fn transmit(ws: &mut Client, frame: Frame) {
    ws.send(Message::binary(frame.encode().unwrap()))
        .await
        .unwrap();
}
pub async fn closed(ws: &mut Client, expected: u16) {
    let msg = timeout(Duration::from_secs(3), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Close(Some(close)) = msg else {
        panic!("expected close")
    };
    assert_eq!(u16::from(close.code), expected);
}
impl Fixture {
    async fn socket(&self, role: Role) -> Client {
        self.connect(self.request(Some(&self.token(role))))
            .await
            .unwrap()
    }
    async fn peer(&self, role: Role) -> Peer {
        let mut peer = Peer {
            socket: self.socket(role).await,
            file: ClientFile::new("main".into()),
            tab: DocumentBuffer::new(
                Some(self.dir.path().join("main.tex")),
                BufferKind::Document,
                "",
            ),
        };
        assert!(!peer.begin().await);
        peer
    }
    fn text(&self) -> Vec<u8> {
        self.server.project.lock().unwrap().text["main"].bytes()
    }
}
impl Peer {
    async fn begin(&mut self) -> bool {
        transmit(&mut self.socket, self.file.begin(&self.tab).unwrap()).await;
        self.receive().await
    }
    async fn receive(&mut self) -> bool {
        let frame = receive(&mut self.socket).await;
        self.file.receive(&mut self.tab, &mut None, &frame).unwrap()
    }
    async fn publish(&mut self) {
        let update = self.file.publish(&self.tab, false).unwrap().unwrap();
        transmit(&mut self.socket, update).await;
    }
    fn text(&self) -> String {
        self.tab.rope().to_string()
    }
}

#[tokio::test]
async fn comments_reconnect_restart_and_disk_change() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut a = f.peer(Role::Editor).await;
    let mut b = f.peer(Role::Host).await;
    let id = a
        .tab
        .create_review_as(2..7, "review", "guest_test3\n!")
        .unwrap();
    a.publish().await;
    tokio::join!(a.receive(), b.receive());
    assert_eq!(b.tab.reviews()[0].span, Some(2..7));
    a.socket.close(None).await.unwrap();
    b.tab.reply_review(&id, "response", "Host").unwrap();
    b.tab.resolve_review(&id, true).unwrap();
    b.publish().await;
    b.receive().await;
    a.socket = f.socket(Role::Editor).await;
    a.begin().await;
    assert!(a.tab.reviews()[0].resolved);
    let root = f.dir.path();
    let data = root.join(".texterm");
    let path = root.join("main.tex");
    assert_eq!(std::fs::read_to_string(&path)?, "ç ã é 😀");
    let reopened = Project::open(root, &data, false)?;
    let t = reopened.text["main"].buffer.reviews().pop().unwrap();
    assert!(t.resolved);
    assert_eq!(t.messages.len(), 2);
    assert_eq!(t.messages[0].0, "guest_test3");
    assert_eq!(t.messages[1].0, "Host");
    assert_eq!(t.span, Some(2..7));
    std::fs::write(&path, "changed externally")?;
    let changed = Project::open(root, &data, false)?;
    assert!(changed.text["main"].buffer.reviews()[0].span.is_none());
    assert_eq!(changed.text["main"].bytes(), b"changed externally");
    Ok(())
}

#[tokio::test]
async fn delete_thread_is_authorized_synced_and_durable() -> io::Result<()> {
    for role in [Role::Editor, Role::Host] {
        let f = Fixture::start().await?;
        let mut author = f.peer(role).await;
        let id = author.tab.create_review_as(0..1, "test", "Host").unwrap();
        author.publish().await;
        author.receive().await;
        let mut viewer = f.peer(Role::Viewer).await;
        viewer.tab.delete_review(&id).unwrap();
        viewer.publish().await;
        closed(&mut viewer.socket, 4005).await;
        let mut other = f.peer(Role::Editor).await;
        assert_eq!(other.tab.reviews().len(), 1);
        author.tab.delete_review(&id).unwrap();
        author.publish().await;
        tokio::join!(author.receive(), other.receive());
        assert!(other.tab.reviews().is_empty());
        let root = f.dir.path();
        let reopened = Project::open(root, &root.join(".texterm"), false)?;
        assert!(reopened.text["main"].buffer.reviews().is_empty());
        assert_eq!(std::fs::read_to_string(root.join("main.tex"))?, "ç ã é 😀");
    }
    Ok(())
}

#[tokio::test]
async fn viewer_comment_rejected_before_persistence() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut viewer = f.peer(Role::Viewer).await;
    assert!(viewer.file.viewer);
    viewer.tab.create_review_as(0..1, "denied", "Host").unwrap();
    viewer.publish().await;
    closed(&mut viewer.socket, 4005).await;
    assert!(f.server.project.lock().unwrap().meta.reviews.is_empty());
    Ok(())
}
#[tokio::test]
async fn seed_once_reconnect_converges_with_concurrent_edits_and_deletes() -> io::Result<()> {
    let f = Fixture::start().await?;
    let (mut a, mut b) = tokio::join!(f.peer(Role::Host), f.peer(Role::Editor));
    for peer in [&a, &b] {
        assert_eq!(peer.text(), "ç ã é 😀")
    }
    a.socket.close(None).await.unwrap();
    a.tab.replace(0..1, "offline");
    b.tab.replace(b.tab.len()..b.tab.len(), " online");
    b.publish().await;
    b.receive().await;
    a.socket = f.socket(Role::Host).await;
    assert!(!a.begin().await);
    a.publish().await;
    tokio::join!(a.receive(), b.receive());
    assert_eq!(a.text(), "offline ã é 😀 online");
    assert_eq!(a.text().as_bytes(), b.text().as_bytes());
    assert_eq!(f.text(), a.text().as_bytes());
    a.socket.close(None).await.unwrap();
    a.tab.replace(0..7, "");
    a.socket = f.socket(Role::Host).await;
    assert!(!a.begin().await);
    a.publish().await;
    tokio::join!(a.receive(), b.receive());
    assert_eq!(b.text(), " ã é 😀 online");
    assert_eq!(a.text(), b.text());
    Ok(())
}
#[tokio::test]
async fn invited_editor_discovers_shared_ids_and_retries() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut retry = sync::Reconnect::default();
    let token = f.token(Role::Editor);
    let root = f.dir.path().canonicalize()?;
    let file = root.join("ç ã é 😀.tex");
    std::fs::write(&file, "other")?;
    let key = f.server.open_text(&root, &file)?;
    for _ in 0..2 {
        let mut ws = retry.connect(f.addr, "paper", &token).await?;
        ws.send(frame(FrameKind::Control, b"LIST_TEXT")).await?;
        let listing = ws.receive().await?.unwrap();
        let names: HashMap<String, String> = serde_json::from_slice(&listing.payload)?;
        assert_eq!(names["main"], "main.tex");
        assert_eq!(names[&key], "ç ã é 😀.tex");
    }
    Ok(())
}

#[tokio::test]
async fn viewer_update_is_closed_before_merge_or_fanout() -> io::Result<()> {
    let f = Fixture::start().await?;
    let (mut a, mut b) = tokio::join!(f.peer(Role::Viewer), f.peer(Role::Editor));
    a.tab.replace(0..1, "forbidden");
    a.publish().await;
    closed(&mut a.socket, 4005).await;
    command(&mut b.socket, "PING", "PONG").await;
    assert_eq!(f.text(), "ç ã é 😀".as_bytes());
    Ok(())
}
#[tokio::test]
async fn deleted_offline_file_becomes_unsaved_scratch() -> io::Result<()> {
    let f = Fixture::start().await?;
    let (mut a, mut b) = tokio::join!(f.peer(Role::Editor), f.peer(Role::Host));
    a.socket.close(None).await.unwrap();
    a.tab.replace(0..0, "offline ");
    let path = f.dir.path().join("main.tex");
    std::fs::remove_file(&path)?;
    a.socket = f.socket(Role::Editor).await;
    assert!(a.begin().await);
    assert!(b.receive().await);
    assert_eq!(a.text(), "offline ç ã é 😀");
    assert!(a.tab.path.is_none() && a.tab.dirty && a.tab.file_doc().is_none());
    f.server.flush_text(true)?;
    assert!(!path.exists());
    Ok(())
}
#[tokio::test]
async fn crlf_debounce_and_file_isolation() -> io::Result<()> {
    let f = Fixture::start().await?;
    let path = f.dir.path().canonicalize()?.join("other.tex");
    let raw = "ç ã é 😀\r\n";
    std::fs::write(&path, raw)?;
    let key = f.server.open_text(&f.dir.path().canonicalize()?, &path)?;
    let (mut a, mut b) = tokio::join!(f.peer(Role::Editor), f.peer(Role::Host));
    a.file = ClientFile::new(key);
    a.tab = DocumentBuffer::new(Some(path.clone()), BufferKind::Document, raw);
    assert!(!a.begin().await);
    assert_eq!(a.text(), raw);
    a.tab.replace(0..0, "hello\n");
    a.publish().await;
    a.receive().await;
    f.server.flush_text(false)?;
    assert_eq!(std::fs::read_to_string(&path)?, raw);
    tokio::time::sleep(Duration::from_millis(300)).await;
    f.server.flush_text(false)?;
    assert_eq!(std::fs::read_to_string(&path)?, "hello\r\nç ã é 😀\r\n");
    command(&mut b.socket, "PING", "PONG").await;
    assert_eq!(f.text(), b.text().as_bytes());
    Ok(())
}
#[tokio::test]
async fn rate_limit_is_per_connection() -> io::Result<()> {
    let f = Fixture::start().await?;
    let token = f.token(Role::Editor);
    let mut a = f.connect(f.request(Some(&token))).await.unwrap();
    let mut b = f.connect(f.request(Some(&token))).await.unwrap();
    for _ in 0..150 {
        if a.feed(Message::binary(
            frame(FrameKind::Control, b"PING").encode()?,
        ))
        .await
        .is_err()
        {
            break;
        }
    }
    let _ = a.flush().await;
    timeout(Duration::from_secs(4), async {
        while let Some(Ok(message)) = a.next().await {
            if let Message::Close(Some(close)) = message {
                assert_eq!(u16::from(close.code), 4003);
                return;
            }
        }
        panic!("missing rate-limit close");
    })
    .await
    .unwrap();
    command(&mut b, "PING", "PONG").await;
    Ok(())
}
#[tokio::test]
async fn binary_size_and_version_close_codes() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut a = f.socket(Role::Editor).await;
    send(&mut a, FrameKind::SyncText, &[2, 0]).await;
    closed(&mut a, 4002).await;
    for kind in [FrameKind::Control, FrameKind::FileOp] {
        let mut b = f.socket(Role::Editor).await;
        let mut large = vec![0; transport::CHUNK_SIZE + 3];
        large[0] = kind as u8;
        b.send(Message::binary(large)).await.unwrap();
        closed(&mut b, 4004).await;
    }
    assert_eq!(f.text(), "ç ã é 😀".as_bytes());
    Ok(())
}

/// A thesis in one file opens, and a large paste or a comment on it reaches the others.
#[tokio::test]
async fn a_text_larger_than_a_chunk_is_shared() -> io::Result<()> {
    let text = "ação 🙂 text\n".repeat(1024 * 1024 / 17 + 1);
    assert!(text.len() > 1024 * 1024);
    let f = Fixture::start_with(&text).await?;
    let mut a = f.peer(Role::Editor).await;
    let mut b = f.peer(Role::Viewer).await;
    assert!(a.text() == text && b.text() == text);
    let paste = "ç🙂".repeat(transport::CHUNK_SIZE / 4);
    a.tab.replace(4..4, &paste);
    a.publish().await;
    a.receive().await;
    b.receive().await;
    assert!(a.text().contains(&paste) && b.text() == a.text());
    a.tab.create_review_as(0..4, "review", "Ana").unwrap();
    a.publish().await;
    a.receive().await;
    b.receive().await;
    assert_eq!(b.tab.reviews().len(), 1);
    assert!(f.text() == a.text().into_bytes());
    Ok(())
}

#[tokio::test]
async fn a_session_that_ends_by_an_error_writes_the_text() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut a = f.peer(Role::Editor).await;
    let (sender, commands) = mpsc::channel(1);
    sender.send("OPEN not json".into()).await.unwrap();
    a.tab.replace(0..0, "ação 🙂 ");
    a.publish().await;
    a.receive().await;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let door = (Outside::default(), mpsc::channel(1).1);
    let ended = attend(&listener, &f.server, f.dir.path(), commands, door).await;
    assert!(ended.is_err());
    let written = std::fs::read_to_string(f.dir.path().join("main.tex"))?;
    assert_eq!(written, a.text());
    Ok(())
}

#[tokio::test]
async fn competing_renames_are_serialized_and_keep_replica() -> io::Result<()> {
    let f = Fixture::start().await?;
    let (mut a, mut b) = tokio::join!(f.peer(Role::Editor), f.peer(Role::Host));
    let id = a.tab.shared_id().unwrap().to_owned();
    a.tab.replace(0..0, "ç ã é 😀");
    a.publish().await;
    a.receive().await;
    b.receive().await;
    let one = br#"{"op":"rename","file_id":"main","relative_path":"one.tex"}"#;
    let two = br#"{"op":"rename","file_id":"main","relative_path":"two.tex"}"#;
    tokio::join!(
        send(&mut a.socket, FrameKind::FileOp, one),
        send(&mut b.socket, FrameKind::FileOp, two)
    );
    let mut last = None;
    for seq in 1..=2 {
        let (left, right) = tokio::join!(receive(&mut a.socket), receive(&mut b.socket));
        assert_eq!(left, right);
        assert_eq!(left.kind, FrameKind::FileOp);
        let change: tree::Change = serde_json::from_slice(&left.payload)?;
        assert_eq!(change.seq, seq);
        assert_eq!(change.file_id, "main");
        last = change.relative_path;
    }
    a.tab.undo();
    a.publish().await;
    a.receive().await;
    b.receive().await;
    assert_eq!(a.tab.shared_id(), Some(id.as_str()));
    assert_eq!(a.text(), "ç ã é 😀");
    f.server.flush_text(true)?;
    assert_eq!(
        std::fs::read_to_string(f.dir.path().join(last.unwrap()))?,
        a.text()
    );
    assert!(!f.dir.path().join("main.tex").exists());
    send(
        &mut a.socket,
        FrameKind::FileOp,
        br#"{"op":"delete","file_id":"main","seq":900}"#,
    )
    .await;
    assert_eq!(receive(&mut a.socket).await.payload, b"FILE_REJECTED");
    Ok(())
}

#[tokio::test]
async fn pdf_ready_and_asset_chunks_interleave_with_edits() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut a = f.peer(Role::Editor).await;
    let mut b = f.peer(Role::Editor).await;
    let bytes = Arc::new(
        (0..transport::CHUNK_SIZE * 24 + 11)
            .map(|i| i as u8)
            .collect::<Vec<_>>(),
    );
    let key = crate::files::sha256_hex(&bytes);
    let ready = bundle::PdfReady {
        pdf_hash: key.clone(),
        synctex_hash: "a".repeat(64),
        build_version: 4,
        source_snapshot_seq: 3,
        root_prefix: "/host".into(),
    };
    f.server.compiles.lock().unwrap().latest = Some(bundle::Published {
        ready: ready.clone(),
        manifest: Arc::default(),
        objects: [(key.clone(), bytes.clone())].into(),
    });
    let notice = bundle::Notice::PdfReady(ready).frame();
    f.server.events.send((0, Arc::new(notice.clone()))).unwrap();
    assert_eq!(receive(&mut a.socket).await, notice);
    assert_eq!(receive(&mut b.socket).await, notice);
    let fetch = frame(FrameKind::Control, format!("GET_PDF {key}").as_bytes());
    a.socket
        .feed(Message::binary(fetch.encode()?))
        .await
        .unwrap();
    a.tab.replace(0..1, "edit 🙂");
    a.publish().await;
    b.receive().await;
    assert_eq!(a.text(), b.text());
    let mut ack = false;
    let mut data = Vec::new();
    while data.len() < bytes.len() || !ack {
        let packet = receive(&mut a.socket).await;
        match packet.kind {
            FrameKind::SyncText => {
                assert!(data.len() < bytes.len());
                ack = true;
                a.file.receive(&mut a.tab, &mut None, &packet)?;
            }
            FrameKind::BundleMeta => assert_eq!(packet.transfer_id, Some(7)),
            FrameKind::BundleChunk => {
                assert!(packet.payload.len() <= transport::CHUNK_SIZE);
                data.extend(packet.payload);
            }
            _ => panic!("unexpected frame"),
        }
    }
    assert_eq!(&data, &*bytes);
    let root = f.dir.path().canonicalize()?;
    f.server.save_project_file(
        &root,
        &serde_json::to_string(&(root.join("figure.png"), "asset"))?,
    )?;
    assert_eq!(
        &**f.server
            .fetch_blob("GET_ASSET", &crate::files::sha256_hex(b"asset"))?,
        b"asset"
    );
    assert!(f.server.fetch_blob("GET_ASSET", "main").is_err());
    Ok(())
}
