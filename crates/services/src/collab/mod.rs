//! The computer that hosts a session: `texterm serve`.
//!
//! The idea: who hosts has the project and is the truth; the others have copies that are
//! kept equal. It is a WebSocket server without a screen, which the program opens as
//! another process: if it falls, the editor goes on. Each message is checked against the
//! role of who sent it before doing anything.
//!
//! In: connections with an invite. Out: edits, files, cursors and the PDF. What each one
//! can do, and what is not protected, is in `docs/en/security.md`.
pub mod auth;
pub mod awareness;
pub mod boundary;
pub mod bundle;
pub mod guest;
pub mod isolation;
#[cfg(feature = "p2p")]
pub mod peer;
#[cfg(not(feature = "p2p"))]
#[path = "no_peer.rs"]
pub mod peer;
pub mod storage;
pub mod sync;
pub mod tailscale;
pub mod transport;
pub mod tree;

use crate::files::writer_lock;
use auth::{Access, Grant, Role};
use std::{
    collections::HashMap,
    ffi::OsString,
    io::{self, BufRead, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use storage::Project;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{broadcast, mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};
use transport::{Frame, FrameKind, Transport, WebSocketTransport};

const HELP: &str = "Usage: texterm serve [OPTIONS]

  --project <dir>    Project root (default .)
  --bind <ip>        Local address (default 127.0.0.1)
  --port <port>      TCP port (default 8420)
  --data <dir>       Metadata and bundles (default local app data/texterm/collab/<project_hash>)
  --isolated-session-copy  Confirm a persistent local working copy before hosting
  --initialize       Share current eligible project files and reconcile on restart
  --tailscale        Bind to this device's active Tailscale IPv4
  --logins <list>    With --tailscale, let in only these accounts, verified by Tailscale:
                     ana@ufmg.br,*@ime.usp.br
  --direct <relay>   Invite people outside this network, through iroh. The relay is
                     public, none, or the address of yours. Each guest knocks first
                     with --stdio-control; without it the invite is enough
  --host-compile     Enable host compilation requests (off by default)
  --compile-timeout <seconds>  Host timeout (default 60)
  --max-bundle-bytes <bytes>  Combined PDF and SyncTeX limit (default 64 MiB)
  --stdio-control    Accept ROTATE_TOKEN, GET_INVITE [viewer|editor|host],
                     CONFIRM_COMPILE <id> <allow|deny>, ADMIT <id> <allow|deny>
                     and SHUTDOWN on stdin.
                     A new editor link is printed at launch. Control replies go to stdout.
  -h, --help         Print help

Use WebSocket subprotocol texterm.v1 and Authorization: Bearer <token>
or an initial binary Auth frame containing the token. Stop with Ctrl+C.";

#[derive(Default, Clone, Copy)]
struct Policy {
    host_compile: bool,
    stdio: bool,
    timeout_secs: Option<u64>,
    max_bytes: Option<u64>,
}

struct Options {
    project: PathBuf,
    data: Option<PathBuf>,
    bind: IpAddr,
    port: u16,
    tailscale: bool,
    /// The relay of a direct session.
    direct: Option<String>,
    /// The accounts of Tailscale that may enter; empty, all of the tailnet with the invite.
    logins: String,
    initialize: bool,
    isolated: bool,
    policy: Policy,
}

pub use crate::privacy::redact;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, redact(message))
}

impl Options {
    fn parse(mut args: impl Iterator<Item = OsString>) -> io::Result<Option<Self>> {
        let mut opts = Self {
            project: ".".into(),
            data: None,
            bind: Ipv4Addr::LOCALHOST.into(),
            port: 8420,
            tailscale: false,
            direct: None,
            logins: String::new(),
            initialize: false,
            isolated: false,
            policy: Policy::default(),
        };
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                    .ok_or_else(|| invalid(&format!("expected a value for {}", arg.display())))
            };
            match arg.to_str() {
                Some("-h" | "--help") => return Ok(None),
                Some("--project") => opts.project = value()?.into(),
                Some("--data") => opts.data = Some(value()?.into()),
                Some("--bind") => {
                    opts.bind = value()?
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| invalid("expected an IP address for --bind"))?
                }
                Some("--port") => {
                    opts.port = value()?
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| invalid("expected a TCP port for --port"))?
                }
                Some("--initialize") => opts.initialize = true,
                Some("--isolated-session-copy") => opts.isolated = true,
                Some("--tailscale") => opts.tailscale = true,
                Some("--logins") => opts.logins = value()?.to_string_lossy().into_owned(),
                Some("--direct") => {
                    opts.direct = Some(value()?.to_string_lossy().into_owned());
                }
                Some("--compile-timeout") => {
                    opts.policy.timeout_secs = Some(
                        value()?
                            .to_string_lossy()
                            .parse()
                            .ok()
                            .filter(|n| (1..=3600).contains(n))
                            .ok_or_else(|| invalid("expected 1..3600 seconds"))?,
                    )
                }
                Some("--max-bundle-bytes") => {
                    opts.policy.max_bytes = Some(
                        value()?
                            .to_string_lossy()
                            .parse()
                            .ok()
                            .filter(|n| (1..=boundary::SNAPSHOT_LIMIT).contains(n))
                            .ok_or_else(|| invalid("invalid bundle limit"))?,
                    )
                }
                Some("--host-compile") => opts.policy.host_compile = true,
                Some("--stdio-control") => opts.policy.stdio = true,
                _ => {
                    return Err(invalid(&format!(
                        "unknown argument {} (see --help)",
                        arg.display()
                    )));
                }
            }
        }
        Ok(Some(opts))
    }

    fn address(&self) -> io::Result<SocketAddr> {
        if !self.logins.is_empty() && !self.tailscale {
            return Err(invalid(
                "--logins needs --tailscale, which verifies the accounts",
            ));
        }
        let status = if self.tailscale || (!self.bind.is_loopback() && !self.bind.is_unspecified())
        {
            tailscale::detect(&tailscale::SystemRunner)
        } else {
            tailscale::Status::Stopped
        };
        let ip = if self.tailscale {
            status.bind_address()?
        } else {
            self.bind
        };
        if tailscale::warn_cleartext(ip, status) {
            eprintln!(
                "WARNING: ws:// on {ip} sends tokens and text in clear text. Use --tailscale or a TLS reverse proxy."
            );
        }
        Ok(SocketAddr::new(ip, self.port))
    }
}

pub fn run(args: impl Iterator<Item = OsString>) -> io::Result<()> {
    run_host(args).map_err(|e| io::Error::new(e.kind(), redact(&e.to_string())))
}

fn run_host(args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let Some(opts) = Options::parse(args)? else {
        println!("{HELP}");
        return Ok(());
    };
    let address = opts.address()?;
    if opts.policy.host_compile {
        eprintln!(
            "WARNING: trusted collaborators only. Partial hardening, not an OS sandbox. Host uses latexmk with -no-shell-escape. Tectonic recipes are unsupported."
        );
    }
    let project = writer_lock::canonical_project(&opts.project).map_err(|e| {
        invalid(&format!(
            "cannot open project {}: {e}",
            opts.project.display()
        ))
    })?;
    let sessions = crate::files::folders::collaboration_dir()?.join("sessions");
    if sessions
        .canonicalize()
        .is_ok_and(|s| project.starts_with(s))
    {
        return Err(invalid(
            "Host the original project and select Isolated session copy",
        ));
    }
    let writer = writer_lock::ProjectWriter::acquire(&project)?;
    let copy = isolation::workspace(&project)?;
    if copy.try_exists()? {
        drop(writer);
        if opts.policy.stdio {
            reply("RECOVERY")?;
            return Err(invalid(
                "Unmerged session. Recover or discard it before hosting.",
            ));
        }
        return resolve_console(&copy, true);
    }
    let data = storage::data_dir(&project, opts.data)?;
    let mut copy_writer = None;
    let (host, root) = if opts.isolated {
        let activity = isolation::activity(&copy)?;
        std::fs::create_dir_all(&data)?;
        let Some(root) = isolation::prepare(&project, &data.canonicalize()?, |report| {
            if opts.policy.stdio {
                reply(&format!("PREFLIGHT {}", serde_json::to_string(report)?))?;
            } else if report.blocked {
                return Err(invalid(&report.summary()));
            } else {
                eprintln!(
                    "{} Type COPY to continue or press Enter to cancel.",
                    report.summary()
                );
            }
            Ok(console_line()? == "COPY")
        })?
        else {
            return Ok(());
        };
        copy_writer = Some((writer_lock::ProjectWriter::acquire(&root)?, activity));
        (Project::open_at(&project, &root, &data, true)?, root)
    } else {
        (
            Project::open(&project, &data, opts.initialize)?,
            opts.project,
        )
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?
        .block_on(serve(
            address,
            opts.policy,
            host,
            root,
            (opts.direct, opts.logins),
        ))?;
    drop(copy_writer);
    drop(writer);
    // The owner window takes care of the comparison and of the choices after the process
    // ends.
    if opts.isolated && !opts.policy.stdio {
        resolve_console(&copy, false)?;
    }
    Ok(())
}

fn console_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

fn resolve_console(copy: &std::path::Path, recovery: bool) -> io::Result<()> {
    if recovery {
        eprintln!(
            "Unmerged session at {}. Type RECOVER or DISCARD, or press Enter to cancel.",
            copy.display()
        );
        match console_line()?.as_str() {
            "RECOVER" => (),
            "DISCARD" => return isolation::discard(copy),
            _ => return Err(invalid("Unmerged session retained")),
        }
    }
    let mut choices = vec![];
    loop {
        let pending = isolation::merge(copy, &choices)?;
        if pending.is_empty() {
            return Ok(());
        }
        for item in pending {
            loop {
                eprintln!(
                    "{} · {}. Keep session version (SESSION), Keep original (ORIGINAL), Open comparison (COMPARE), or Enter to defer.",
                    item.name, item.reason
                );
                match console_line()?.as_str() {
                    "SESSION" => {
                        choices.push((item, isolation::Resolution::Session));
                        break;
                    }
                    "ORIGINAL" => {
                        choices.push((item, isolation::Resolution::Original));
                        break;
                    }
                    "COMPARE" => eprintln!("{}", item.comparison()),
                    _ => return Err(invalid("Unmerged session retained")),
                }
            }
        }
    }
}

fn reply(line: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn control_input(enabled: bool) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(16);
    if enabled {
        // A task stopped on standard input would prevent the program from closing with
        // Ctrl+C.
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines().map_while(Result::ok) {
                let stop = line.trim() == "SHUTDOWN";
                if tx.blocking_send(line).is_err() || stop {
                    break;
                }
            }
        });
    }
    rx
}

#[derive(Default)]
struct Compiles {
    next_id: u64,
    version: u64,
    latest: Option<bundle::Published>,
    pending: HashMap<u64, oneshot::Sender<bool>>,
}

/// The way in from outside this network, when the session has one.
#[derive(Default)]
struct Outside {
    door: Option<Arc<peer::Door>>,
    next: u64,
    knocking: HashMap<u64, oneshot::Sender<bool>>,
}

impl Outside {
    /// Who hosts enters by the address of this computer; the others, by the door.
    fn invite(&self, link: String, role: Role) -> io::Result<String> {
        match &self.door {
            Some(door) if role != Role::Host => door.invite(&link),
            _ => Ok(link),
        }
    }

    fn knock(&mut self, knock: peer::Knock) -> io::Result<()> {
        self.knocking.retain(|_, answer| !answer.is_closed());
        self.next += 1;
        self.knocking.insert(self.next, knock.answer);
        let who = serde_json::to_string(&(self.next, knock.name, knock.code))?;
        reply(&format!("KNOCK {who}"))
    }

    fn admit(&mut self, id: &str, allow: bool) -> &'static str {
        let answer = id.parse().ok().and_then(|id| self.knocking.remove(&id));
        match answer.is_some_and(|answer| answer.send(allow).is_ok()) {
            true => "OK ADMIT",
            false => "ERROR nobody is waiting",
        }
    }
}

struct Server {
    project: Mutex<Project>,
    presence: broadcast::Sender<(u64, Frame)>,
    flight: Arc<tokio::sync::Mutex<()>>,
    sequence: std::sync::atomic::AtomicU64,
    project_id: String,
    access: Access,
    logins: String,
    policy: Policy,
    compiles: Mutex<Compiles>,
    events: broadcast::Sender<(u64, Arc<Frame>)>,
}

impl Server {
    fn new(project: Project, policy: Policy) -> io::Result<Self> {
        Ok(Self {
            project_id: project.id.clone(),
            presence: broadcast::channel(128).0,
            sequence: project.meta.seq.into(),
            flight: Default::default(),
            project: Mutex::new(project),
            policy,
            access: Access::new()?,
            logins: String::new(),
            compiles: Mutex::default(),
            events: broadcast::channel(256).0,
        })
    }

    fn invite(&self, address: SocketAddr, role: Role, outside: &Outside) -> io::Result<()> {
        let link = self.access.invite(address, &self.project_id, role)?;
        reply(&format!("INVITE {}", outside.invite(link, role)?))
    }

    fn rotate(&self) -> io::Result<()> {
        self.access.rotate()?;
        self.compiles.lock().unwrap().pending.clear();
        Ok(())
    }

    fn confirm(&self, id: u64, allow: bool) -> &'static str {
        let tx = self.compiles.lock().unwrap().pending.remove(&id);
        if tx.is_some_and(|tx| tx.send(allow).is_ok()) {
            "OK CONFIRM_COMPILE"
        } else {
            "ERROR unknown compile request"
        }
    }

    /// Whether who connects from this address uses an account of the list. The host connects
    /// from the same address the session listens to.
    async fn knows(&self, peer: SocketAddr, own: SocketAddr) -> bool {
        if self.logins.is_empty() || peer.ip() == own.ip() {
            return true;
        }
        let who = move || tailscale::login_of(&tailscale::SystemRunner, peer);
        let login = tokio::task::spawn_blocking(who).await.ok().flatten();
        login.is_some_and(|login| tailscale::is_listed(&login, &self.logins))
    }

    async fn approve(&self) -> io::Result<bool> {
        if !self.policy.host_compile || !self.policy.stdio {
            return Ok(false);
        }
        let (tx, wait) = oneshot::channel();
        let id = {
            let mut compiles = self.compiles.lock().unwrap();
            compiles.pending.retain(|_, tx| !tx.is_closed());
            compiles.next_id += 1;
            let id = compiles.next_id;
            compiles.pending.insert(id, tx);
            id
        };
        reply(&format!("CONFIRM_COMPILE {id}"))?;
        let allowed = matches!(timeout(Duration::from_secs(60), wait).await, Ok(Ok(true)));
        self.compiles.lock().unwrap().pending.remove(&id);
        Ok(allowed)
    }
}

async fn serve(
    address: SocketAddr,
    policy: Policy,
    project: Project,
    root: PathBuf,
    (relay, logins): (Option<String>, String),
) -> io::Result<()> {
    let listener = TcpListener::bind(address).await?;
    let address = listener.local_addr()?;
    let mut server = Server::new(project, policy)?;
    server.logins = logins;
    let server = Arc::new(server);
    let commands = control_input(policy.stdio);
    eprintln!("Listening on ws://{address}");
    if policy.stdio {
        reply(&format!("READY ws://{address}"))?;
    }
    let mut outside = Outside::default();
    let (person, knocks) = mpsc::channel(8);
    let mut watching = JoinSet::new();
    if let Some(relay) = relay {
        let door = Arc::new(peer::Door::open(&relay).await?);
        outside.door = Some(door.clone());
        let person = policy.stdio.then_some(person);
        watching.spawn(async move { door.watch(address, person).await });
    }
    server.invite(address, Role::Editor, &outside)?;
    attend(&listener, &server, &root, commands, (outside, knocks)).await?;
    if policy.stdio {
        reply("OK SHUTDOWN")?;
    }
    Ok(())
}

/// Whatever ends the session, the text not written yet goes to the disk.
async fn attend(
    listener: &TcpListener,
    server: &Arc<Server>,
    root: &Path,
    commands: mpsc::Receiver<String>,
    door: (Outside, mpsc::Receiver<peer::Knock>),
) -> io::Result<()> {
    let mut sessions = JoinSet::new();
    let result = listen(listener, server, root, commands, door, &mut sessions).await;
    sessions.shutdown().await;
    let written = server.flush_text(true);
    if let Err(error) = &written {
        eprintln!("Text flush failed: {error}");
    }
    result.and(written)
}

async fn listen(
    listener: &TcpListener,
    server: &Arc<Server>,
    root: &Path,
    mut commands: mpsc::Receiver<String>,
    (mut outside, mut knocks): (Outside, mpsc::Receiver<peer::Knock>),
    sessions: &mut JoinSet<io::Result<()>>,
) -> io::Result<()> {
    let address = listener.local_addr()?;
    let mut next_id = 0;
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let mut tick = tokio::time::interval(Duration::from_millis(75));
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if let Err(error) = server.flush_text(false) { eprintln!("Text flush failed: {error}"); }
            }
            signal = &mut interrupt => {
                signal?;
                break;
            }
            command = commands.recv(), if server.policy.stdio => {
                let Some(command) = command else { break };
                // Only the parent process has this channel. A disk path coming from the
                // others is never accepted.
                if let Some(data) = command.strip_prefix("OPEN ") {
                    let path: PathBuf = serde_json::from_str(data)?;
                    match server.open_text(root, &path) {
                        Ok(key) => reply(&format!("OPENED {}", serde_json::to_string(&(path, key))?))?,
                        Err(_) => reply(&format!("ERROR OPEN {data}"))?,
                    }
                    continue;
                }
                if let Some(data) = command.strip_prefix("PUBLISH_SAVED ") {
                    let (main, id): (PathBuf, String) = serde_json::from_str(data)?;
                    let host = server.clone();
                    sessions.spawn(async move {
                        if let Err(error) = host.publish_saved(main, id).await {
                            eprintln!("Could not share saved build: {error}");
                        }
                        Ok(())
                    });
                    continue;
                }
                if let Some(data) = command.strip_prefix("SAVE ") {
                    reply(if server.save_project_file(root, data).is_ok() { "OK SAVE" } else { "ERROR SAVE" })?;
                    continue;
                }
                let fields: Vec<_> = command.split_whitespace().collect();
                match fields.as_slice() {
                    ["SHUTDOWN"] => break,
                    ["ROTATE_TOKEN"] => {
                        server.rotate()?;
                        reply("OK ROTATE_TOKEN")?;
                    }
                    ["GET_INVITE"] | ["GET_INVITE", "editor"] => server.invite(address, Role::Editor, &outside)?,
                    ["GET_INVITE", "viewer"] => server.invite(address, Role::Viewer, &outside)?,
                    ["GET_INVITE", "host"] => server.invite(address, Role::Host, &outside)?,
                    ["CONFIRM_COMPILE", id, verdict @ ("allow" | "deny")] => {
                        reply(server.confirm(id.parse().unwrap_or_default(), *verdict == "allow"))?;
                    }
                    ["ADMIT", id, verdict @ ("allow" | "deny")] => {
                        reply(outside.admit(id, *verdict == "allow"))?;
                    }
                    _ => reply("ERROR invalid control command")?,
                }
            }
            Some(knock) = knocks.recv() => outside.knock(knock)?,
            Some(_) = sessions.join_next() => {}
            connection = listener.accept(), if sessions.len() < 64 => {
                match connection {
                    Ok((stream, _)) => {
                        next_id += 1;
                        sessions.spawn(session(stream, server.clone(), next_id));
                    }
                    // One guest who gave up halfway is not the end for the others. The
                    // pause keeps an error that lasts from spinning.
                    Err(error) => {
                        eprintln!("A connection failed: {error}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Action<'a> {
    Deny,
    Ping,
    ListText,
    ListTree,
    Watch,
    FileOp,
    Fetch(u64, &'a str),
    Cursor,
    Sync,
    Edit,
    Compile,
    Rotate,
    Confirm(u64, bool),
}

// Classifies once, before touching a document, starting a transfer or publishing. Who
// only reads may ask for the state, but never send differences.
fn authorize(role: Role, frame: &Frame) -> Action<'_> {
    use Action::*;
    let writer = matches!(role, Role::Editor | Role::Host);
    match frame.kind {
        FrameKind::Auth | FrameKind::BundleMeta | FrameKind::BundleChunk => Deny,
        FrameKind::Awareness if frame.payload.len() <= 1024 => Cursor,
        FrameKind::Awareness => Deny,
        FrameKind::SyncText if writer || sync::read_request(frame) => Sync,
        FrameKind::SyncText => Deny,
        FrameKind::FileOp if writer => FileOp,
        FrameKind::FileOp => Deny,
        FrameKind::Comment => {
            if writer {
                Edit
            } else {
                Deny
            }
        }
        FrameKind::Control => match std::str::from_utf8(&frame.payload) {
            Ok("WATCH_BUILD") => Watch,
            Ok("PING") => Ping,
            Ok("LIST_TREE") => ListTree,
            Ok("LIST_TEXT") => ListText,
            Ok("REQUEST_COMPILE") if writer => Compile,
            Ok("ROTATE_TOKEN") if role == Role::Host => Rotate,
            Ok(cmd) => match cmd.split_once(' ') {
                Some(("GET_TEXT" | "GET_ASSET" | "GET_PDF" | "GET_BUILD" | "GET_SOURCE", id))
                    if !id.is_empty() =>
                {
                    frame
                        .transfer_id
                        .map_or(Deny, |transfer| Fetch(transfer, id))
                }
                Some(("CONFIRM_COMPILE", args)) if role == Role::Host => {
                    match args.split_once(' ') {
                        Some((id, verdict @ ("allow" | "deny"))) => id
                            .parse()
                            .map_or(Deny, |id| Confirm(id, verdict == "allow")),
                        _ => Deny,
                    }
                }
                _ => Deny,
            },
            Err(_) => Deny,
        },
    }
}

async fn session(stream: TcpStream, server: Arc<Server>, id: u64) -> io::Result<()> {
    stream.set_nodelay(true)?;
    if !server
        .knows(stream.peer_addr()?, stream.local_addr()?)
        .await
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let (mut socket, grant) =
        WebSocketTransport::accept(stream, &server.access, &server.project_id).await?;
    let mut revoked = grant.revoked.clone();
    // Valid for the whole session, with slow participants, writes and approvals.
    let mut visible = false;
    let result = tokio::select! {
        biased;
        _ = revoked.changed() => socket.reject(transport::AUTH_REVOKED).await,
        result = exchange(&mut socket, &server, id, grant,&mut visible) => result,
    };
    if visible {
        let _ = server.presence.send((id, awareness::departed(id)));
    }
    result
}

#[cfg(test)]
async fn send_bytes(socket: &mut impl Transport, transfer: u64, bytes: &[u8]) -> io::Result<()> {
    socket
        .send(Frame {
            kind: FrameKind::BundleMeta,
            transfer_id: Some(transfer),
            payload: (bytes.len() as u64).to_be_bytes().to_vec(),
        })
        .await?;
    for chunk in transport::chunks(transfer, bytes) {
        socket.send(chunk).await?;
    }
    Ok(())
}

async fn exchange(
    socket: &mut WebSocketTransport,
    server: &Arc<Server>,
    id: u64,
    grant: Grant,
    visible: &mut bool,
) -> io::Result<()> {
    let mut events = server.events.subscribe();
    let mut presence = server.presence.subscribe();
    let mut transfers = bundle::Transfers::default();
    let (responses, mut replies) = mpsc::channel::<&'static str>(4);
    let mut requests = JoinSet::new();
    let mut watching = false;
    let mut subscriptions = HashMap::new();
    let mut bucket = auth::Bucket::full(sync::BURST);
    loop {
        let frame = tokio::select! {
            biased;
            Some(status)=replies.recv()=>{
                socket.send(Frame{kind:FrameKind::Control,transfer_id:None,payload:status.as_bytes().to_vec()}).await?;
                continue
            }
            Some(_)=requests.join_next()=>continue,
            event = events.recv() => {
                let (source, frame) = event.map_err(|_| io::ErrorKind::ConnectionAborted)?;
                if source != id && (watching || frame.kind!=FrameKind::Control || frame.payload.starts_with(b"{\"PdfReady\"")) && sync::subscribed(&subscriptions, &frame) {
                    socket.send((*frame).clone()).await?;
                }
                continue;
            }
            frame = socket.receive() => match frame? {
                Some(frame) => frame,
                None => return Ok(()),
            },
            event=presence.recv()=>{
                if let Ok((peer,frame))=event && peer!=id {socket.send(frame).await?;}
                continue
            }
            _=tokio::task::yield_now(),if transfers.pending()=>{
                socket.send(transfers.next_frame()).await?;
                continue
            }
        };
        let action = authorize(grant.role, &frame);
        if frame.kind == FrameKind::SyncText && action == Action::Deny {
            return socket.reject(transport::FORBIDDEN_ROLE).await;
        }
        if !bucket.take(std::time::Instant::now(), sync::BURST, 32.0) {
            return socket.reject(transport::RATE_LIMIT).await;
        }
        let response = match action {
            Action::Sync => {
                if frame.payload.first() != Some(&sync::VERSION) {
                    return socket.reject(transport::VERSION_MISMATCH).await;
                }
                match server.sync_text(id, &mut subscriptions, &frame, grant.role == Role::Viewer) {
                    Ok(response) => socket.send(response).await?,
                    Err(e) if e.kind() == io::ErrorKind::FileTooLarge => {
                        return socket.reject(transport::FRAME_TOO_LARGE).await;
                    }
                    Err(_) => return socket.reject(transport::INVALID_FRAME).await,
                }
                continue;
            }
            Action::Deny => "FORBIDDEN",
            Action::Ping => "PONG",
            Action::FileOp => {
                match serde_json::from_slice(&frame.payload)
                    .map_err(io::Error::from)
                    .and_then(|op| server.file_op(op))
                {
                    Ok(()) => continue,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => "FILE_EXISTS",
                    Err(_) => "FILE_REJECTED",
                }
            }
            Action::ListText | Action::ListTree => {
                let payload = if action == Action::ListTree {
                    server.project.lock().unwrap().listing()?
                } else {
                    server.list_text()?
                };
                if payload.len() <= transport::CHUNK_SIZE {
                    socket.send(Frame { payload, ..frame }).await?;
                } else if let Some(transfer) = frame.transfer_id {
                    transfers.enqueue(transfer, Arc::new(payload))?;
                } else {
                    return socket.reject(transport::FRAME_TOO_LARGE).await;
                }
                continue;
            }
            Action::Watch => {
                watching = true;
                let frame = server
                    .compiles
                    .lock()
                    .unwrap()
                    .latest
                    .as_ref()
                    .map(|b| bundle::Notice::PdfReady(b.ready.clone()).frame());
                if let Some(frame) = frame {
                    socket.send(frame).await?;
                }
                socket
                    .send(
                        bundle::Notice::SourceChanged(
                            server.sequence.load(std::sync::atomic::Ordering::SeqCst),
                        )
                        .frame(),
                    )
                    .await?;
                continue;
            }
            Action::Compile if requests.len() >= 2 => "COMPILE_BUSY",
            Action::Compile => {
                let host = server.clone();
                let sender = responses.clone();
                requests.spawn(async move {
                    if let Err(error) = host.compile(sender.clone()).await {
                        eprintln!("Host compilation failed");
                        let code = if crate::compiler::runner::host_missing_input(&error) {
                            "COMPILE_MISSING_INPUT"
                        } else {
                            "COMPILE_FAILED"
                        };
                        let _ = sender.send(code).await;
                    }
                });
                continue;
            }
            Action::Confirm(id, allow) => server.confirm(id, allow),
            Action::Rotate => {
                server.rotate()?;
                return socket.reject(transport::AUTH_REVOKED).await;
            }
            Action::Cursor if !awareness::is_chat(&frame) && !grant.allow_cursor() => {
                "RATE_LIMITED"
            }
            Action::Cursor => {
                if let Some(frame) = awareness::relay(id, frame) {
                    *visible = true;
                    let _ = server.presence.send((id, frame));
                }
                continue;
            }
            Action::Edit => {
                let _ = server.events.send((id, Arc::new(frame)));
                continue;
            }
            Action::Fetch(transfer, key) => {
                let cmd = std::str::from_utf8(&frame.payload)
                    .unwrap()
                    .split_once(' ')
                    .unwrap()
                    .0;
                let bytes = server.fetch_blob(cmd, key);
                if let Ok(bytes) = bytes {
                    transfers.enqueue(transfer, bytes)?;
                    continue;
                }
                "NOT_FOUND"
            }
        };
        socket
            .send(Frame {
                kind: FrameKind::Control,
                transfer_id: frame.transfer_id,
                payload: response.as_bytes().to_vec(),
            })
            .await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_cli_options() -> io::Result<()> {
        let opts = Options::parse(std::iter::empty())?.unwrap();
        assert_eq!(opts.address()?, "127.0.0.1:8420".parse().unwrap());
        assert_eq!(opts.project, PathBuf::from("."));
        assert!(!opts.isolated);
        assert!(opts.data.is_none() && !opts.policy.host_compile && !opts.policy.stdio);
        let opts = Options::parse(
            [
                "--project",
                "ç ã é 😀",
                "--data",
                "other",
                "--port",
                "0",
                "--host-compile",
                "--isolated-session-copy",
                "--stdio-control",
                "--direct",
                "none",
            ]
            .into_iter()
            .map(Into::into),
        )?
        .unwrap();
        assert_eq!(opts.project, PathBuf::from("ç ã é 😀"));
        assert!(opts.policy.host_compile && opts.policy.stdio);
        assert!(opts.isolated);
        assert_eq!(opts.direct.as_deref(), Some("none"));
        assert_eq!(opts.data, Some("other".into()));
        assert!(Options::parse(["--bind", "bad"].into_iter().map(Into::into)).is_err());
        Ok(())
    }
}
#[cfg(test)]
mod security_tests;
