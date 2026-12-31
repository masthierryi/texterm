use super::*;
use futures_util::{SinkExt, StreamExt};
use std::path::Path;
use tokio_tungstenite::{
    WebSocketStream, client_async,
    tungstenite::{
        Error, Message, client::IntoClientRequest, handshake::client::Request, http::StatusCode,
    },
};

type Client = WebSocketStream<TcpStream>;

struct Fixture {
    addr: SocketAddr,
    dir: tempfile::TempDir,
    server: Arc<Server>,
}

impl Fixture {
    async fn start() -> io::Result<Self> {
        Self::start_with("ç ã é 😀").await
    }

    async fn start_with(text: &str) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().canonicalize()?.join("main.tex");
        std::fs::write(&path, text)?;
        let mut meta = storage::Metadata::default();
        meta.files.insert("main".into(), "main.tex".into());
        let data = dir.path().join(".texterm");
        storage::Storage::open(&data)?.0.save(&meta)?;
        let mut project = Project::open(dir.path(), &data, false)?;
        project.id = "paper".into();
        let policy = Policy {
            host_compile: true,
            stdio: true,
            ..Default::default()
        };
        let server = Arc::new(Server::new(project, policy)?);
        let host = server.clone();
        tokio::spawn(async move {
            for id in 1..=u64::MAX {
                let (stream, _) = listener.accept().await.unwrap();
                tokio::spawn(session(stream, host.clone(), id));
            }
        });
        Ok(Self { addr, server, dir })
    }

    fn token(&self, role: Role) -> String {
        let link = self.server.access.invite(self.addr, "paper", role).unwrap();
        link.split_once('#').unwrap().1.to_owned()
    }

    fn request(&self, bearer: Option<&str>) -> Request {
        let mut request = format!("ws://{}/paper", self.addr)
            .into_client_request()
            .unwrap();
        let headers = request.headers_mut();
        headers.insert("Sec-WebSocket-Protocol", "texterm.v1".parse().unwrap());
        if let Some(token) = bearer {
            headers.insert("Authorization", format!("Bearer {token}").parse().unwrap());
        }
        request
    }

    async fn connect(&self, request: Request) -> Result<Client, Error> {
        let tcp = TcpStream::connect(self.addr).await?;
        client_async(request, tcp).await.map(|pair| pair.0)
    }

    async fn reject(&self, req: Request, expected: StatusCode) {
        let Err(Error::Http(response)) = self.connect(req).await else {
            panic!("expected HTTP refusal");
        };
        assert_eq!(response.status(), expected);
    }
}

fn frame(kind: FrameKind, data: &[u8]) -> Frame {
    Frame {
        kind,
        transfer_id: (kind != FrameKind::Auth).then_some(7),
        payload: data.to_vec(),
    }
}

async fn send(ws: &mut Client, kind: FrameKind, data: &[u8]) {
    ws.send(Message::binary(frame(kind, data).encode().unwrap()))
        .await
        .unwrap();
}

async fn receive(ws: &mut Client) -> Frame {
    let msg = timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    Frame::decode(&msg.into_data()).unwrap()
}

async fn command(ws: &mut Client, cmd: &str, expected: &str) {
    send(ws, FrameKind::Control, cmd.as_bytes()).await;
    let response = receive(ws).await;
    assert_eq!(response.transfer_id, Some(7));
    assert_eq!(response.kind, FrameKind::Control);
    assert_eq!(response.payload, expected.as_bytes());
}

async fn disconnected(ws: &mut Client) {
    assert!(matches!(
        timeout(Duration::from_secs(2), ws.next()).await,
        Ok(None | Some(Err(_) | Ok(Message::Close(_))))
    ));
}

mod sync_tests;

#[test]
fn redact_before_error_and_debug_output() {
    let text = "ç ã é 😀 texterm://localhost:8420/p#secret\naUtHoRiZaTiOn: Bearer private\nAuthorization: Basic hidden";
    for rendered in [
        redact(text),
        invalid(text).to_string(),
        format!("{:?}", frame(FrameKind::Auth, text.as_bytes())),
    ] {
        for secret in ["secret", "private", "hidden"] {
            assert!(!rendered.contains(secret));
        }
    }
    assert!(redact(text).starts_with("ç ã é 😀"));
}

#[test]
fn restart_reads_canonical_tracked_files() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let data = dir.path().join(".texterm");
    let (store, mut meta) = storage::Storage::open(&data)?;
    meta.files.insert("main".into(), "ç ã é 😀.tex".into());
    store.save(&meta)?;
    let mut previous = None;
    for text in ["before", "after"] {
        std::fs::write(dir.path().join("ç ã é 😀.tex"), text)?;
        let project = Project::open(dir.path(), &data, false)?;
        assert_eq!(project.fetch("main")?, text.as_bytes());
        if let Some(id) = previous {
            assert_eq!(project.id, id);
        }
        previous = Some(project.id);
    }
    Ok(())
}

#[tokio::test]
async fn query_origin_and_version_checked_before_auth() -> io::Result<()> {
    let f = Fixture::start().await?;
    let token = f.token(Role::Viewer);
    let request = || f.request(Some(&token));
    let mut req = request();
    *req.uri_mut() = format!("ws://{}/paper?token={token}", f.addr)
        .parse()
        .unwrap();
    f.reject(req, StatusCode::BAD_REQUEST).await;
    for origin in ["null", "https://other.invalid", "http://127.0.0.1:1"] {
        let mut req = request();
        req.headers_mut().insert("Origin", origin.parse().unwrap());
        f.reject(req, StatusCode::FORBIDDEN).await;
    }
    let mut req = request();
    req.headers_mut()
        .insert("Sec-WebSocket-Protocol", "texterm.v2".parse().unwrap());
    f.reject(req, StatusCode::UPGRADE_REQUIRED).await;
    let mut req = request();
    req.headers_mut()
        .insert("Origin", format!("http://{}", f.addr).parse().unwrap());
    let mut ws = f.connect(req).await.unwrap();
    command(&mut ws, "PING", "PONG").await;
    Ok(())
}

#[tokio::test]
async fn spoofed_forwarded_for_does_not_reset_peer_limit() -> io::Result<()> {
    let f = Fixture::start().await?;
    for i in 0..auth::BURST {
        let mut req = f.request(Some(&format!("wrong{i}")));
        req.headers_mut()
            .insert("X-Forwarded-For", format!("192.0.2.{i}").parse().unwrap());
        f.reject(req, StatusCode::UNAUTHORIZED).await;
    }
    f.reject(f.request(None), StatusCode::TOO_MANY_REQUESTS)
        .await;
    Ok(())
}

#[tokio::test]
async fn deadline_covers_stalled_http_and_missing_initial_auth() -> io::Result<()> {
    let f = Fixture::start().await?;
    let stalled = TcpStream::connect(f.addr).await?;
    let mut ws = f.connect(f.request(None)).await.unwrap();
    timeout(Duration::from_secs(7), stalled.readable()).await??;
    assert_eq!(stalled.try_read(&mut [0])?, 0);
    disconnected(&mut ws).await;
    Ok(())
}

#[tokio::test]
async fn first_frame_must_authenticate_and_cannot_escalate() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut ws = f.connect(f.request(None)).await.unwrap();
    send(&mut ws, FrameKind::Control, b"PING").await;
    disconnected(&mut ws).await;
    let mut ws = f.connect(f.request(None)).await.unwrap();
    send(&mut ws, FrameKind::Auth, b"wrong").await;
    sync_tests::closed(&mut ws, 4001).await;
    let mut ws = f.connect(f.request(None)).await.unwrap();
    send(&mut ws, FrameKind::Auth, f.token(Role::Viewer).as_bytes()).await;
    command(&mut ws, "PING", "PONG").await;
    send(&mut ws, FrameKind::Auth, f.token(Role::Host).as_bytes()).await;
    assert_eq!(receive(&mut ws).await.payload, b"FORBIDDEN");
    command(&mut ws, "ROTATE_TOKEN", "FORBIDDEN").await;
    Ok(())
}

#[test]
fn every_role_and_frame_kind_fails_closed() {
    use FrameKind::*;
    for role in [Role::Viewer, Role::Editor, Role::Host] {
        let allowed = |kind, bytes: &[u8]| authorize(role, &frame(kind, bytes)) != Action::Deny;
        for kind in [Auth, BundleMeta, BundleChunk] {
            assert!(!allowed(kind, b"PING"));
        }
        for kind in [SyncText, FileOp, Comment] {
            assert_eq!(allowed(kind, b"update"), role != Role::Viewer);
        }
        assert!(allowed(Awareness, b"cursor"));
        assert!(!allowed(Awareness, &[0; 1025]));
        for cmd in ["PING", "GET_TEXT main", "GET_PDF main", "GET_ASSET main"] {
            assert!(allowed(Control, cmd.as_bytes()));
        }
        assert_eq!(allowed(Control, b"REQUEST_COMPILE"), role != Role::Viewer);
        for cmd in ["ROTATE_TOKEN", "CONFIRM_COMPILE 1 allow"] {
            assert_eq!(allowed(Control, cmd.as_bytes()), role == Role::Host);
        }
        for cmd in ["UNKNOWN", "CONFIRM_COMPILE 1 maybe", "PING\nROTATE_TOKEN"] {
            assert!(!allowed(Control, cmd.as_bytes()));
        }
    }
}

#[tokio::test]
async fn viewer_can_fetch_and_send_cursors_but_cannot_publish_updates() -> io::Result<()> {
    let f = Fixture::start().await?;
    let mut viewer = f
        .connect(f.request(Some(&f.token(Role::Viewer))))
        .await
        .unwrap();
    let mut editor = f
        .connect(f.request(Some(&f.token(Role::Editor))))
        .await
        .unwrap();
    command(&mut editor, "PING", "PONG").await;
    send(&mut viewer, FrameKind::Control, b"GET_TEXT main").await;
    assert_eq!(receive(&mut viewer).await.kind, FrameKind::BundleMeta);
    assert_eq!(receive(&mut viewer).await.payload, "ç ã é 😀".as_bytes());
    for kind in [FrameKind::FileOp, FrameKind::Comment] {
        send(&mut viewer, kind, b"forbidden").await;
        assert_eq!(receive(&mut viewer).await.payload, b"FORBIDDEN");
    }
    command(&mut viewer, "REQUEST_COMPILE", "FORBIDDEN").await;
    let cursor=br#"{"display_name":"Alice","accent":[1,2,3],"file_id":"main","cursor":2,"selection":null}"#;
    send(&mut viewer, FrameKind::Awareness, cursor).await;
    let forwarded = receive(&mut editor).await;
    assert_eq!(forwarded.kind, FrameKind::Awareness);
    assert_eq!(forwarded.payload, cursor);
    assert_eq!(forwarded.transfer_id, Some(1));
    // The cursors have a limit, shared by the credential; a line of the chat is never lost to it.
    let line = br#"{"chat":"@all","display_name":"Alice","accent":[1,2,3]}"#;
    for _ in 0..25 {
        send(&mut viewer, FrameKind::Awareness, cursor).await;
    }
    send(&mut viewer, FrameKind::Awareness, line).await;
    timeout(Duration::from_secs(2), async {
        while receive(&mut editor).await.payload != line {}
    })
    .await
    .expect("the line arrives");
    while let Ok(Some(Ok(_))) = timeout(Duration::from_millis(100), viewer.next()).await {}
    send(&mut viewer, FrameKind::SyncText, b"update").await;
    disconnected(&mut viewer).await;
    assert_eq!(receive(&mut editor).await, awareness::departed(1));
    Ok(())
}

#[tokio::test]
async fn host_confirmation_and_rotation_disconnect_idle_and_waiting_sessions() -> io::Result<()> {
    let f = Fixture::start().await?;
    let token = f.token(Role::Editor);
    let mut idle = f.connect(f.request(Some(&token))).await.unwrap();
    let mut editing = f.connect(f.request(Some(&token))).await.unwrap();
    let mut host = f
        .connect(f.request(Some(&f.token(Role::Host))))
        .await
        .unwrap();
    for id in 1..=2 {
        send(&mut editing, FrameKind::Control, b"REQUEST_COMPILE").await;
        timeout(Duration::from_secs(2), async {
            while !f.server.compiles.lock().unwrap().pending.contains_key(&id) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        if id == 1 {
            command(&mut idle, "CONFIRM_COMPILE 1 allow", "FORBIDDEN").await;
            command(&mut host, "CONFIRM_COMPILE 1 deny", "OK CONFIRM_COMPILE").await;
            assert_eq!(receive(&mut editing).await.payload, b"COMPILE_DENIED");
        }
    }
    send(&mut host, FrameKind::Control, b"ROTATE_TOKEN").await;
    sync_tests::closed(&mut idle, 4001).await;
    sync_tests::closed(&mut editing, 4001).await;
    sync_tests::closed(&mut host, 4001).await;
    assert!(f.server.compiles.lock().unwrap().pending.is_empty());
    f.reject(f.request(Some(&token)), StatusCode::UNAUTHORIZED)
        .await;
    let mut fresh = f
        .connect(f.request(Some(&f.token(Role::Editor))))
        .await
        .unwrap();
    command(&mut fresh, "PING", "PONG").await;
    Ok(())
}

mod tree_tests;

#[test]
fn private_save_confined_to_project() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("project");
    std::fs::create_dir(&root)?;
    let root = root.canonicalize()?;
    let text = "ç ã é 😀\nSHUTDOWN";
    let project = Project::open(&root, &root.join(".texterm"), false)?;
    let server = Server::new(project, Default::default())?;
    let save = |path: &Path| {
        server.save_project_file(&root, &serde_json::to_string(&(path, text)).unwrap())
    };
    let file = root.join("ç ã é 😀.tex");
    save(&file)?;
    assert_eq!(std::fs::read_to_string(file)?, text);
    assert!(save(&root.join("../outside.tex")).is_err());
    Ok(())
}
