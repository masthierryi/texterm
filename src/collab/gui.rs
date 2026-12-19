//! The GUI owns the process. Only its worker owns the Host credential and socket.
use super::{
    Frame, FrameKind,
    bundle::{Notice, PdfReady},
    guest,
    sync::{ClientFile, Packet, Reconnect},
    tailscale::{self, Status},
    transport::Transport,
    tree,
};
use crate::{
    compiler::runner,
    config::{CollabBindMode, Config},
};
use crate::{
    editor::buffer::{BufferKind, DocumentBuffer},
    snippets::engine::Tabstops,
};
use std::{
    collections::{HashMap, HashSet},
    io::{self, BufRead, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc as channel;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid collaboration invite")
}

pub(super) fn parse_invite(link: &str) -> io::Result<(SocketAddr, &str, &str)> {
    let (endpoint, token) = link
        .strip_prefix("texterm://")
        .and_then(|s| s.split_once('#'))
        .ok_or_else(invalid)?;
    let (addr, project) = endpoint.split_once('/').ok_or_else(invalid)?;
    let address: SocketAddr = addr.parse().map_err(|_| invalid())?;
    if address.port() == 0
        || [project, token]
            .iter()
            .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(invalid());
    }
    Ok((address, project, token))
}

pub(crate) struct TreeChange {
    pub old: PathBuf,
    pub new: Option<PathBuf>,
}

enum Download {
    Build(PdfReady),
    Asset(String, String),
}
enum Request {
    Asset(String, String),
    Rotate,
    Open(PathBuf),
    Confirm(u64, bool),
}

enum Event {
    Connected(String, channel::UnboundedSender<Outgoing>, tree::Listing),
    Offline,
    Opened(PathBuf, String),
    Failed(PathBuf),
    Text(Frame),
    Change(tree::Change),
    Rejected,
    Confirm(u64, bool),
    Sequence(u64),
    Installed(guest::Installed),
    Unavailable,
    Asset(bool),
}

enum Outgoing {
    Send(Frame, Option<mpsc::Sender<bool>>),
    Save(String, mpsc::Sender<bool>),
}

struct Server {
    link: Option<channel::UnboundedSender<Outgoing>>,
    files: HashMap<PathBuf, ClientFile>,
    opening: HashSet<PathBuf>,
    inbox: Vec<Frame>,
    restart: bool,
    listing: tree::Listing,
    refresh: bool,
    changes: Vec<TreeChange>,
    root: PathBuf,
    child: Option<Child>,
    guest: bool,
    compile: bool,
    revision: u64,
    installed: Option<guest::Installed>,
    reload: bool,
    unavailable: bool,
    rc: bool,
    last_checked: HashMap<PathBuf, (ropey::Rope, bool)>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    requests: channel::UnboundedSender<Request>,
    events: mpsc::Receiver<Event>,
    invite: Option<String>,
    confirm: Option<u64>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let Some(child) = &mut self.child else { return };
        let deadline = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(15));
        }
        #[cfg(windows)]
        if self
            .job
            .as_ref()
            .is_some_and(runner::process_tree::terminate)
        {
            let _ = child.wait();
            return;
        }
        runner::kill_process_tree(child);
        let _ = child.wait();
    }
}

fn command(exe: PathBuf, root: &Path, c: &Config) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["serve", "--project"]).arg(root).args([
        "--bind",
        "127.0.0.1",
        "--port",
        &c.collab_port.to_string(),
        "--stdio-control",
    ]);
    if c.collab_bind_mode == CollabBindMode::Tailscale {
        cmd.arg("--tailscale");
    }
    if c.collab_host_compile {
        cmd.arg("--host-compile");
    }
    if c.allow_latexmkrc {
        cmd.arg("--allow-latexmkrc");
    }
    if let Some(path) = &c.collab_data_dir {
        cmd.arg("--data").arg(path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

impl Server {
    fn changed(&mut self, old: String, new: Option<&str>) {
        let old = self
            .root
            .join(Path::new(&old).components().collect::<PathBuf>());
        let new = new.map(|n| {
            self.root
                .join(Path::new(n).components().collect::<PathBuf>())
        });
        self.opening.remove(&old);
        if let Some(file) = self.files.remove(&old)
            && let Some(path) = &new
        {
            self.files.insert(path.clone(), file);
        }
        self.changes.push(TreeChange { old, new });
    }

    fn snapshot(&mut self, listing: tree::Listing) {
        for (id, old) in std::mem::take(&mut self.listing.files) {
            let new = listing.files.get(&id);
            if new != Some(&old) {
                self.changed(old, new.map(String::as_str));
            }
        }
        self.listing = listing;
        self.refresh = true;
    }

    fn change(&mut self, change: tree::Change) {
        if change.seq <= self.listing.seq {
            return;
        }
        if let Some(id) = change.replaced
            && let Some(old) = self.listing.files.remove(&id)
        {
            self.changed(old, None);
        }
        if let Some(old) = self.listing.files.remove(&change.file_id) {
            self.changed(old, change.relative_path.as_deref());
        }
        if let Some(name) = change.relative_path {
            self.listing.files.insert(change.file_id, name);
        }
        self.listing.seq = change.seq;
        self.refresh = true;
    }

    fn sync_buffers(
        &mut self,
        buffers: &mut [DocumentBuffer],
        active: usize,
        stops: &mut Option<Tabstops>,
    ) -> io::Result<()> {
        self.files
            .retain(|path, _| buffers.iter().any(|b| b.path.as_ref() == Some(path)));
        for frame in std::mem::take(&mut self.inbox) {
            let p = Packet::parse(&frame)?;
            let Some((path, file)) = self.files.iter_mut().find(|(_, f)| f.key() == p.key) else {
                continue;
            };
            let Some((index, b)) = buffers
                .iter_mut()
                .enumerate()
                .find(|(_, b)| b.path.as_ref() == Some(path))
            else {
                continue;
            };
            let mut none = None;
            if file.receive(b, if index == active { stops } else { &mut none }, &frame)? {
                let path = path.clone();
                self.files.remove(&path);
                self.opening.insert(path);
            }
        }
        let Some(link) = &self.link else {
            return Ok(());
        };
        let restart = std::mem::take(&mut self.restart);
        for b in buffers.iter_mut() {
            let Some(path) = b.path.as_ref() else {
                continue;
            };
            if !path.starts_with(&self.root)
                || b.kind != BufferKind::Tex
                || b.review_snapshot
                || !crate::project::tex(path)
            {
                continue;
            }
            let Some(file) = self.files.get_mut(path) else {
                if !self.opening.contains(path) && path.is_file() {
                    self.opening.insert(path.clone());
                    if self.guest {
                        let name = tree::local_name(&self.root, path)?;
                        if let Some((key, _)) = self.listing.files.iter().find(|(_, n)| **n == name)
                        {
                            self.files
                                .insert(path.clone(), ClientFile::new(key.clone()));
                            self.opening.remove(path);
                        }
                        continue;
                    }
                    self.requests
                        .send(Request::Open(path.clone()))
                        .map_err(|_| io::ErrorKind::BrokenPipe)?;
                }
                continue;
            };
            let frame = if restart || !file.started() || file.ready() && b.shared_id().is_none() {
                Some(file.begin(b)?)
            } else {
                file.publish(b, false)?
            };
            if let Some(frame) = frame {
                link.send(Outgoing::Send(frame, None))
                    .map_err(|_| io::ErrorKind::BrokenPipe)?;
            }
        }
        Ok(())
    }

    fn start(root: &Path, c: &Config, initialize: bool) -> io::Result<Self> {
        let mut cmd = command(std::env::current_exe()?, root, c);
        if initialize {
            cmd.arg("--initialize");
        }
        let mut server = Self::spawn(root, cmd)?;
        server.compile = c.collab_host_compile;
        Ok(server)
    }

    fn spawn(root: &Path, mut cmd: Command) -> io::Result<Self> {
        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        let job = runner::process_tree::attach(&child);
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (stop, shutdown) = tokio::sync::oneshot::channel();
        let (requests, mut rx) = channel::unbounded_channel();
        let (tx, events) = mpsc::channel();
        let (lines, mut stdout) = channel::channel(32);
        thread::spawn(move || {
            let lines_out = io::BufReader::new(output).lines().map_while(Result::ok);
            // The child in the loopback test also prints a libtest banner.
            #[cfg(test)]
            let lines_out = lines_out.skip_while(|s| !s.starts_with("READY "));
            for line in lines_out {
                // Drain through EOF so the child can flush OK SHUTDOWN even
                // after the session has stopped consuming responses.
                let _ = lines.blocking_send(line);
            }
        });
        let project = root.to_owned();
        thread::spawn(move || {
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()
            {
                runtime.block_on(async {
                    tokio::select! {
                        _ = session(&mut input, &mut stdout, &mut rx, &tx,&project,None) => {},
                        _ = shutdown => {},
                    }
                });
            }
            let _ = writeln!(input, "SHUTDOWN");
        });
        let mut server = Self::new(root, stop, requests, events);
        server.child = Some(child);
        #[cfg(windows)]
        {
            server.job = job;
        }
        Ok(server)
    }

    fn new(
        root: &Path,
        stop: tokio::sync::oneshot::Sender<()>,
        requests: channel::UnboundedSender<Request>,
        events: mpsc::Receiver<Event>,
    ) -> Self {
        Self {
            root: root.to_owned(),
            files: HashMap::new(),
            opening: HashSet::new(),
            inbox: Vec::new(),
            link: None,
            restart: false,
            listing: tree::Listing::default(),
            refresh: false,
            changes: Vec::new(),
            child: None,
            guest: false,
            compile: false,
            revision: 0,
            installed: None,
            reload: false,
            unavailable: false,
            rc: false,
            last_checked: HashMap::new(),
            #[cfg(windows)]
            job: None,
            stop: Some(stop),
            requests,
            events,
            invite: None,
            confirm: None,
        }
    }
}

type Lines = channel::Receiver<String>;
async fn next(lines: &mut Lines) -> io::Result<String> {
    lines
        .recv()
        .await
        .ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
}

async fn connect(
    input: &mut impl Write,
    lines: &mut Lines,
    rotate: bool,
) -> io::Result<(String, String)> {
    if rotate {
        writeln!(input, "ROTATE_TOKEN")?;
        while next(lines).await? != "OK ROTATE_TOKEN" {}
        writeln!(input, "GET_INVITE editor")?;
    } else if !next(lines).await?.starts_with("READY ws://") {
        return Err(invalid());
    }
    let editor = next(lines).await?;
    let editor = editor.strip_prefix("INVITE ").ok_or_else(invalid)?;
    let (address, project, _) = parse_invite(editor)?;
    writeln!(input, "GET_INVITE host")?;
    let host = next(lines).await?;
    let host = host.strip_prefix("INVITE ").ok_or_else(invalid)?;
    let (addr, id, _) = parse_invite(host)?;
    if (addr, id) != (address, project) {
        return Err(invalid());
    }
    Ok((host.to_owned(), editor.to_owned()))
}

// Establish the authoritative baseline before enabling any edits. Earlier
// broadcasts on this socket are already reflected in that baseline.
pub(super) async fn list_tree(socket: &mut impl Transport) -> io::Result<tree::Listing> {
    let transfer_id = Some(1);
    socket
        .send(Frame {
            kind: FrameKind::Control,
            transfer_id,
            payload: b"LIST_TREE".to_vec(),
        })
        .await?;
    let mut data = Vec::new();
    let mut length = None;
    loop {
        let frame = socket
            .receive()
            .await?
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        if frame.transfer_id != transfer_id {
            continue;
        }
        match frame.kind {
            FrameKind::Control => return Ok(serde_json::from_slice(&frame.payload)?),
            FrameKind::BundleMeta => {
                let size = u64::from_be_bytes(frame.payload.try_into().map_err(|_| invalid())?);
                if size > super::boundary::SNAPSHOT_LIMIT {
                    return Err(io::ErrorKind::FileTooLarge.into());
                }
                length = Some(size);
            }
            FrameKind::BundleChunk => {
                let size = length.ok_or_else(invalid)?;
                data.extend_from_slice(&frame.payload);
                if data.len() as u64 > size {
                    return Err(invalid());
                }
                if data.len() as u64 == size {
                    return Ok(serde_json::from_slice(&data)?);
                }
            }
            _ => {}
        }
    }
}

async fn session(
    input: &mut impl Write,
    lines: &mut Lines,
    requests: &mut channel::UnboundedReceiver<Request>,
    events: &mpsc::Sender<Event>,
    root: &Path,
    guest_link: Option<String>,
) -> io::Result<()> {
    let mut rotate = false;
    'credentials: loop {
        let (host, invite) = if let Some(link) = &guest_link {
            (link.clone(), String::new())
        } else {
            tokio::time::timeout(Duration::from_secs(15), connect(input, lines, rotate)).await??
        };
        let downloads = download_worker(host.clone(), root.to_owned(), events.clone());

        let (addr, id, token) = parse_invite(&host)?;
        let mut retry = Reconnect::default();
        loop {
            let Ok(mut socket) = retry.connect(addr, id, token).await else {
                if guest_link.is_none() && lines.is_closed() {
                    return Ok(());
                }
                let _ = events.send(Event::Offline);
                continue;
            };
            let Ok(listing) = list_tree(&mut socket).await else {
                let _ = events.send(Event::Offline);
                continue;
            };
            let mut latest = 0;
            socket.send(control("WATCH_BUILD")).await?;
            let (link, mut outgoing) = channel::unbounded_channel::<Outgoing>();
            events
                .send(Event::Connected(invite.clone(), link, listing))
                .map_err(|_| io::ErrorKind::BrokenPipe)?;
            let mut saving: Option<mpsc::Sender<bool>> = None;
            loop {
                tokio::select! {
                    frame = socket.receive() => {
                        let Ok(Some(frame)) = frame else { break };
                        if frame.kind == FrameKind::FileOp {
                            let _ = events.send(Event::Change(serde_json::from_slice(&frame.payload)?));
                        } else if frame.kind == FrameKind::Control {
                            if let Ok(notice)=serde_json::from_slice::<Notice>(&frame.payload){
                                match notice{
                                    Notice::PdfReady(ready) if ready.build_version>latest=>{
                                        latest=ready.build_version;
                                        let _=downloads.send(Download::Build(ready));
                                    }
                                    Notice::SourceChanged(seq)=>{let _=events.send(Event::Sequence(seq));}
                                    _=>{}
                                }
                            }else if matches!(&frame.payload[..],b"COMPILE_DENIED"|b"COMPILE_FAILED"|b"FORBIDDEN"){
                                let _=events.send(Event::Unavailable);
                            }else if frame.payload.starts_with(b"FILE_") {
                                let _ = events.send(Event::Rejected);
                            }
                        } else if frame.kind == FrameKind::SyncText {
                            if frame.transfer_id == Some(0) && let Some(done) = saving.take() {
                                let _ = done.send(Packet::parse(&frame)?.saved() == Some(true));
                            }
                            let _ = events.send(Event::Text(frame));
                        }
                    }
                    Some(out) = outgoing.recv() => match out {
                        Outgoing::Send(frame, done) => {
                            if socket.send(frame).await.is_err() { break }
                            if done.is_some() { saving = done; }
                        }
                        Outgoing::Save(data, done) => {
                            writeln!(input, "SAVE {data}")?;
                            saving = Some(done);
                        }
                    },
                    line = next(lines), if guest_link.is_none() => {
                        let line = line?;
                        if let Some(data) = line.strip_prefix("OPENED ") {
                            let (path, key) = serde_json::from_str(data)?;
                            let _ = events.send(Event::Opened(path, key));
                        } else if let Some(data) = line.strip_prefix("ERROR OPEN ") {
                            let _ = events.send(Event::Failed(serde_json::from_str(data)?));
                        } else if matches!(line.as_str(), "OK SAVE" | "ERROR SAVE") {
                            if let Some(done) = saving.take() {
                                let _ = done.send(line == "OK SAVE");
                            }
                        } else if let Some(id) = line.strip_prefix("CONFIRM_COMPILE ").and_then(|s| s.parse().ok()) {
                            let _ = events.send(Event::Confirm(id,false));
                        }else if let Some(id)=line.strip_prefix("ConfirmRequired ").and_then(|s|s.split_whitespace().next()?.parse().ok()){
                            let _=events.send(Event::Confirm(id,true));
                        }
                    }
                    request = requests.recv() => match request {
                        None => return Ok(()),
                        Some(Request::Asset(name,hash))=>{let _=downloads.send(Download::Asset(name,hash));}
                        Some(Request::Rotate) => {
                            rotate = true;
                            continue 'credentials;
                        }
                        Some(Request::Open(path)) => writeln!(input, "OPEN {}", serde_json::to_string(&path)?)?,
                        Some(Request::Confirm(id, allow)) => {
                            let verdict = if allow { "allow" } else { "deny" };
                            writeln!(input, "CONFIRM_COMPILE {id} {verdict}")?;
                        }
                    }
                }
            }
            let _ = events.send(Event::Offline);
        }
    }
}

fn control(s: &str) -> Frame {
    Frame {
        kind: FrameKind::Control,
        transfer_id: None,
        payload: s.as_bytes().to_vec(),
    }
}

fn download_worker(
    link: String,
    root: PathBuf,
    events: mpsc::Sender<Event>,
) -> mpsc::Sender<Download> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
        else {
            return;
        };
        for job in rx {
            let event = runtime.block_on(async {
                match job {
                    Download::Build(ready) => match tokio::time::timeout(
                        Duration::from_secs(120),
                        guest::install(&link, &root, ready),
                    )
                    .await
                    {
                        Ok(Ok(build)) => Event::Installed(build),
                        _ => Event::Unavailable,
                    },
                    Download::Asset(name, digest) => Event::Asset(matches!(
                        tokio::time::timeout(
                            Duration::from_secs(30),
                            guest::asset(&link, &root, &name, &digest)
                        )
                        .await,
                        Ok(Ok(()))
                    )),
                }
            });
            if events.send(event).is_err() {
                break;
            }
        }
    });
    tx
}

#[derive(Default)]
pub struct Collaboration {
    server: Option<Server>,
    probe: Option<mpsc::Receiver<Status>>,
    pub status: Option<Status>,
    pub error: Option<&'static str>,
    pub asset_reload: bool,
}

impl Collaboration {
    /// Start the guest transport for an empty, caller-owned project mirror.
    /// The worker materializes project files before announcing the first listing.
    pub fn connect_guest(&mut self, root: &Path, link: &str) -> io::Result<()> {
        parse_invite(link)?;
        if self.running() || std::fs::read_dir(root)?.next().is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let root = root.canonicalize()?;
        let link = link.to_owned();
        let (stop, shutdown) = tokio::sync::oneshot::channel();
        let (requests, mut rx) = channel::unbounded_channel();
        let (tx, events) = mpsc::channel();
        let mut server = Server::new(&root, stop, requests, events);
        server.guest = true;
        server.compile = true;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        thread::spawn(move || {
            let mut sink = io::sink();
            let mut lines = channel::channel(1).1;
            runtime.block_on(async {
                tokio::select! {
                    _=async{
                        tokio::time::timeout(Duration::from_secs(90),guest::mirror(&link,&root)).await??;
                        session(&mut sink,&mut lines,&mut rx,&tx,&root,Some(link)).await
                    }=>{},
                    _=shutdown=>{}
                }
            });
        });
        self.server = Some(server);
        Ok(())
    }
    pub(crate) fn guest(&self) -> bool {
        self.server.as_ref().is_some_and(|s| s.guest)
    }
    pub(crate) fn uses_host_compile(&self) -> bool {
        self.server.as_ref().is_some_and(|s| s.compile)
    }
    pub(crate) fn request_compile(&mut self) -> bool {
        let Some(s) = self.server.as_mut().filter(|s| s.compile) else {
            return false;
        };
        s.unavailable = s.link.as_ref().is_none_or(|link| {
            link.send(Outgoing::Send(control("REQUEST_COMPILE"), None))
                .is_err()
        });
        true
    }
    pub(crate) fn take_pdf(&mut self) -> Option<PathBuf> {
        let s = self.server.as_mut()?;
        if !std::mem::take(&mut s.reload) {
            return None;
        }
        Some(s.installed.as_ref()?.main.clone())
    }
    pub(crate) fn overlay(&mut self, buffers: &[DocumentBuffer]) -> Option<&'static str> {
        let s = self.server.as_mut()?;
        if (s.compile || s.installed.is_some()) && (s.link.is_none() || s.unavailable) {
            return Some("Host compile unavailable");
        }
        let installed = s.installed.as_ref()?;
        let changed = buffers.iter().any(|b| {
            let Some(path) = b
                .path
                .as_ref()
                .filter(|p| p.starts_with(&s.root) && crate::project::tex(p))
            else {
                return false;
            };
            if let Some((revision, stale)) = s.last_checked.get(path)
                && revision.is_instance(b.rope())
            {
                return *stale;
            }
            let stale = installed
                .sources
                .get(path)
                .is_none_or(|snap| snap.differs(b.rope()));
            s.last_checked
                .insert(path.clone(), (b.rope().clone(), stale));
            stale
        });
        Some(if installed.revision.stale(s.revision, changed) {
            "PDF: Host-compiled · stale PDF"
        } else {
            "PDF: Host-compiled"
        })
    }
    pub(crate) fn request_asset(&self, path: &Path) {
        if let Some(s) = self.server.as_ref().filter(|s| s.guest)
            && path.metadata().is_ok_and(|m| m.len() == 0)
            && let Ok(name) = tree::local_name(&s.root, path)
            && let Some((id, _)) = s.listing.files.iter().find(|(_, n)| **n == name)
            && let Some(digest) = s.listing.assets.get(id)
        {
            let _ = s.requests.send(Request::Asset(name, digest.clone()));
        }
    }
    pub(crate) fn approving_rc(&self) -> bool {
        self.server.as_ref().is_some_and(|s| s.rc)
    }
    pub fn detect(&mut self) {
        if self.probe.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.probe = Some(rx);
        self.status = None;
        thread::spawn(move || {
            let _ = tx.send(tailscale::detect(&tailscale::SystemRunner));
        });
    }

    pub fn start(&mut self, root: Option<&Path>, c: &Config) {
        self.launch(root, c, false);
    }

    pub(crate) fn initialize(&mut self, root: Option<&Path>, c: &Config) {
        self.launch(root, c, true);
    }

    fn launch(&mut self, root: Option<&Path>, c: &Config, initialize: bool) {
        if self.running() || !c.collab_enabled {
            return;
        }
        let Some(root) = root else {
            self.error = Some("Open a project folder first.");
            return;
        };
        self.error = None;
        match Server::start(root, c, initialize) {
            Ok(server) => self.server = Some(server),
            Err(_) => self.error = Some("Could not start the collaboration server."),
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, root: Option<&Path>) {
        if let Some(rx) = &self.probe {
            match rx.try_recv() {
                Ok(status) => {
                    self.status = Some(status);
                    self.probe = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100))
                }
                Err(_) => {
                    self.probe = None;
                    self.status = Some(Status::Stopped);
                }
            }
        }
        let Some(server) = &mut self.server else {
            return;
        };
        if root != Some(server.root.as_path()) {
            self.stop();
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        loop {
            match server.events.try_recv() {
                Ok(Event::Connected(link, sender, listing)) => {
                    if !server.guest && server.invite.as_ref() != Some(&link) {
                        ctx.copy_text(link.clone());
                    }
                    if !server.guest {
                        server.invite = Some(link);
                    }
                    server.opening.clear();
                    server.snapshot(listing);
                    server.link = Some(sender);
                    server.restart = true;
                    self.error = None;
                }
                Ok(Event::Offline) => {
                    server.link = None;
                    self.error = Some(
                        "Reconnecting. Offline edits are in memory only and will be lost on exit.",
                    );
                }
                Ok(Event::Change(change)) => server.change(change),
                Ok(Event::Rejected) => self.error = Some("Server rejected the file change."),
                Ok(Event::Text(frame)) => server.inbox.push(frame),
                Ok(Event::Opened(path, key)) => {
                    server.opening.remove(&path);
                    server
                        .files
                        .entry(path)
                        .or_insert_with(|| ClientFile::new(key));
                }
                Ok(Event::Failed(path)) => {
                    server.opening.insert(path);
                    self.error = Some("Could not open project text for collaboration.");
                }
                Ok(Event::Sequence(seq)) => server.revision = seq,
                Ok(Event::Installed(build)) => {
                    if build.missing {
                        self.error = Some("SyncTeX skipped missing local sources.");
                    }
                    server.installed = Some(build);
                    server.unavailable = false;
                    server.reload = true;
                    server.last_checked.clear();
                }
                Ok(Event::Unavailable) => server.unavailable = true,
                Ok(Event::Asset(ok)) => {
                    if ok {
                        self.asset_reload = true
                    } else {
                        self.error = Some("Asset download failed.")
                    }
                }
                Ok(Event::Confirm(id, rc)) => {
                    server.rc = rc;
                    if let Some(old) = server.confirm.replace(id) {
                        let _ = server.requests.send(Request::Confirm(old, false));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    // Keep an established session offline until the user stops it.
                    // Never silently fall back to local tree edits after a crash.
                    server.link = None;
                    if !server.guest && server.invite.is_none() {
                        self.stop();
                    }
                    self.error =
                        Some("Server disconnected. Check the project lock, port and network.");
                    break;
                }
            }
        }
    }

    pub(crate) fn sync_buffers(
        &mut self,
        buffers: &mut [DocumentBuffer],
        active: usize,
        stops: &mut Option<Tabstops>,
    ) {
        let Some(server) = &mut self.server else {
            for b in buffers {
                if b.shared_id().is_some() {
                    b.detach_shared_text()
                }
            }
            return;
        };
        if let Err(e) = server.sync_buffers(buffers, active, stops) {
            self.error = Some(if e.kind() == io::ErrorKind::FileTooLarge {
                "Text update exceeds the collaboration frame limit."
            } else {
                "Collaboration update failed. Keep the tab open."
            });
        }
    }

    pub(crate) fn tree_online(&self) -> bool {
        self.server
            .as_ref()
            .is_some_and(|s| s.link.as_ref().is_some_and(|link| !link.is_closed()))
    }

    pub(crate) fn take_changes(&mut self) -> Option<Vec<TreeChange>> {
        let server = self.server.as_mut()?;
        std::mem::take(&mut server.refresh).then(|| std::mem::take(&mut server.changes))
    }

    pub(crate) fn edit_tree(
        &self,
        op: crate::project::Operation,
        source: &Path,
        name: &str,
        dest: Option<&Path>,
        overwrite: bool,
    ) -> io::Result<()> {
        use crate::project::Operation;
        let s = self
            .server
            .as_ref()
            .filter(|_| self.tree_online())
            .ok_or(io::ErrorKind::NotConnected)?;
        let file_id = || -> io::Result<String> {
            let path = tree::local_name(&s.root, source)?;
            s.listing
                .files
                .iter()
                .find(|(_, n)| **n == path)
                .map(|(id, _)| id.clone())
                .ok_or(io::ErrorKind::NotFound.into())
        };
        let target = |parent: &Path| -> io::Result<String> {
            if name.is_empty() || name.contains(['/', '\\', ':']) || matches!(name, "." | "..") {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let path = parent.join(name);
            let relative = tree::local_name(&s.root, &path)?;
            if !overwrite && path.try_exists()? {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            Ok(relative)
        };
        let command = match op {
            Operation::File => tree::Command::Create {
                relative_path: target(source)?,
                overwrite,
            },
            Operation::Rename => match dest {
                Some(dir) => tree::Command::Move {
                    file_id: file_id()?,
                    relative_path: target(dir)?,
                    overwrite,
                },
                None => tree::Command::Rename {
                    file_id: file_id()?,
                    relative_path: target(source.parent().ok_or(io::ErrorKind::InvalidInput)?)?,
                    overwrite,
                },
            },
            Operation::Delete => tree::Command::Delete {
                file_id: file_id()?,
            },
            Operation::Folder => return Err(io::ErrorKind::Unsupported.into()),
        };
        // This channel belongs to exactly one socket. Nothing survives a disconnect.
        let frame = Frame {
            kind: FrameKind::FileOp,
            transfer_id: None,
            payload: serde_json::to_vec(&command)?,
        };
        s.link
            .as_ref()
            .unwrap()
            .send(Outgoing::Send(frame, None))
            .map_err(|_| io::ErrorKind::NotConnected.into())
    }

    pub fn stop(&mut self) {
        self.server = None;
    }
    pub fn running(&self) -> bool {
        self.server.is_some()
    }
    pub fn invite(&self) -> Option<&str> {
        self.server.as_ref()?.invite.as_deref()
    }
    pub fn rotate(&mut self) {
        if let Some(server) = &mut self.server
            && !server.guest
        {
            server.link = None;
            server.invite = None;
            server.confirm = None;
            let _ = server.requests.send(Request::Rotate);
        }
    }
    pub fn pending(&self) -> Option<u64> {
        self.server.as_ref()?.confirm
    }
    pub fn confirm(&mut self, allow: bool) {
        if let Some(server) = &mut self.server
            && let Some(id) = server.confirm.take()
        {
            let _ = server.requests.send(Request::Confirm(id, allow));
        }
    }
    pub fn owns(&self, path: &Path) -> bool {
        self.server
            .as_ref()
            .is_some_and(|s| path.starts_with(&s.root))
    }
    pub(crate) fn save_buffer(&mut self, path: &Path, b: &DocumentBuffer) -> io::Result<()> {
        if !crate::project::tex(path) || b.shared_id().is_none() && !path.try_exists()? {
            return self.save(path, b.rope().to_string());
        }
        let server = self.server.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let link = server.link.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let file = server
            .files
            .get_mut(path)
            .ok_or(io::ErrorKind::NotConnected)?;
        let frame = file.publish(b, true)?.ok_or(io::ErrorKind::NotConnected)?;
        let (tx, rx) = mpsc::channel();
        link.send(Outgoing::Send(frame, Some(tx)))
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(true) => Ok(()),
            _ => Err(io::Error::other("Server flush unconfirmed")),
        }
    }
    pub fn save(&mut self, path: &Path, text: String) -> io::Result<()> {
        if self.guest() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let link = self
            .server
            .as_ref()
            .and_then(|s| s.link.as_ref())
            .ok_or(io::ErrorKind::NotConnected)?;
        let (tx, rx) = mpsc::channel();
        let data = serde_json::to_string(&(path, text))?;
        link.send(Outgoing::Save(data, tx))
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(io::Error::other("Server could not save project file")),
            Err(_) => Err(io::Error::other("Server save unconfirmed")),
        }
    }
}

#[cfg(test)]
#[tokio::test]
async fn large_listing_reassembles_before_tree_is_enabled() -> io::Result<()> {
    use std::collections::VecDeque;
    struct Loopback(VecDeque<Frame>);
    impl Transport for Loopback {
        async fn send(&mut self, frame: Frame) -> io::Result<()> {
            if frame.kind != FrameKind::Control {
                self.0.push_back(frame);
            }
            Ok(())
        }
        async fn receive(&mut self) -> io::Result<Option<Frame>> {
            Ok(self.0.pop_front())
        }
    }
    let mut socket = Loopback(VecDeque::new());
    let listing = tree::Listing {
        seq: 42,
        assets: Default::default(),
        files: (0..5000)
            .map(|i| (format!("file-{i}"), format!("ç ã é 😀 {i}.tex")))
            .collect(),
    };
    super::send_bytes(&mut socket, 1, &serde_json::to_vec(&listing)?).await?;
    assert!(socket.0.len() > 2);
    let got = list_tree(&mut socket).await?;
    assert_eq!(got.seq, 42);
    assert_eq!(got.files, listing.files);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_parsing_redacts_errors() {
        let token = "ab".repeat(32);
        let project = "cd".repeat(32);
        let link = format!("texterm://127.0.0.1:8420/{project}#{token}");
        let (addr, id, secret) = parse_invite(&link).unwrap();
        assert_eq!(addr.port(), 8420);
        assert_eq!(id, project);
        assert_eq!(secret, token);
        for bad in [
            link.replace("127.0.0.1", "ç ã é 😀"),
            link.replace("texterm", "ws"),
            format!("{link}#"),
            link.replace(&project, "../bad"),
        ] {
            let error = parse_invite(&bad).unwrap_err();
            assert!(!format!("{error:?} {error}").contains(&token));
        }
    }

    #[test]
    fn host_lifecycle() -> io::Result<()> {
        use crate::collab::writer::ProjectWriter;
        const CHILD: &str = "TEXTERM_TEST_COLLAB_CHILD";
        if let Some(root) = std::env::var_os(CHILD) {
            let c = Config {
                collab_port: 0,
                ..Default::default()
            };
            let cmd = command(std::env::current_exe()?, Path::new(&root), &c);
            return crate::collab::run(cmd.get_args().skip(1).map(ToOwned::to_owned));
        }
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let mut child = Command::new(std::env::current_exe()?);
        child
            .args([
                "--exact",
                "collab::gui::tests::host_lifecycle",
                "--nocapture",
                "--quiet",
            ])
            .env(CHILD, &root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let server = Server::spawn(&root, child)?;
        let pid = server.child.as_ref().unwrap().id();
        let mut state = Collaboration {
            server: Some(server),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let wait = |state: &mut Collaboration| {
            let until = Instant::now() + Duration::from_secs(10);
            while state.invite().is_none() {
                state.poll(&ctx, Some(&root));
                assert!(
                    state.running() && Instant::now() < until,
                    "Host connection failed"
                );
                thread::sleep(Duration::from_millis(10));
            }
        };
        wait(&mut state);
        let file = root.join("main.tex");
        assert!(ProjectWriter::local(&file).is_err());
        let before = state.invite().unwrap().to_owned();
        state.rotate();
        wait(&mut state);
        assert!(state.invite().unwrap() != before);
        assert_eq!(
            state.server.as_ref().unwrap().child.as_ref().unwrap().id(),
            pid
        );
        state.save(&file, "ç ã é 😀".into())?;
        assert_eq!(std::fs::read_to_string(&file)?, "ç ã é 😀");
        let mut tabs = [DocumentBuffer::new(
            Some(file.clone()),
            BufferKind::Tex,
            "ç ã é 😀",
        )];
        let until = Instant::now() + Duration::from_secs(5);
        while tabs[0].file_doc().is_none() {
            state.poll(&ctx, Some(&root));
            state.sync_buffers(&mut tabs, 0, &mut None);
            assert!(
                Instant::now() < until,
                "host tab never joined: {:?}",
                state.error
            );
            thread::sleep(Duration::from_millis(10));
        }
        tabs[0].replace(0..1, "host");
        state.save_buffer(&file, &tabs[0])?;
        assert_eq!(std::fs::read_to_string(&file)?, "host ã é 😀");
        let temp = tempfile::tempdir()?;
        let mirror = temp.path().canonicalize()?;
        let mut guest = Collaboration::default();
        guest.connect_guest(&mirror, state.invite().unwrap())?;
        let until = Instant::now() + Duration::from_secs(10);
        while !guest.tree_online() {
            guest.poll(&ctx, Some(&mirror));
            assert!(Instant::now() < until, "mirror failed: {:?}", guest.error);
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            std::fs::read_to_string(mirror.join("main.tex"))?,
            "host ã é 😀"
        );
        guest.stop();
        let shared = tabs[0].shared_id().unwrap().to_owned();
        state.edit_tree(
            crate::project::Operation::Rename,
            &file,
            "renamed.tex",
            None,
            false,
        )?;
        let until = Instant::now() + Duration::from_secs(5);
        while !state
            .server
            .as_ref()
            .unwrap()
            .files
            .contains_key(&root.join("renamed.tex"))
        {
            state.poll(&ctx, Some(&root));
            assert!(Instant::now() < until, "rename was not acknowledged");
            thread::sleep(Duration::from_millis(10));
        }
        tabs[0].path = Some(root.join("renamed.tex"));
        state.sync_buffers(&mut tabs, 0, &mut None);
        assert_eq!(tabs[0].shared_id(), Some(shared.as_str()));
        state.rotate();
        assert!(!state.tree_online());
        for op in [
            crate::project::Operation::File,
            crate::project::Operation::Rename,
            crate::project::Operation::Delete,
        ] {
            assert_eq!(
                state
                    .edit_tree(op, &root, "offline.tex", None, false)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotConnected
            );
        }
        wait(&mut state);
        assert!(!root.join("offline.tex").exists());
        state.stop();
        let _lease = ProjectWriter::local(&file)?;
        Ok(())
    }

    #[test]
    fn private_save_confined_to_project() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("project");
        std::fs::create_dir(&root)?;
        let root = root.canonicalize()?;
        let text = "ç ã é 😀\nSHUTDOWN";
        let project = super::super::Project::open(&root, &root.join(".texterm"), false, false)?;
        let server = super::super::Server::new(project, Default::default())?;
        let save = |path: &Path| {
            server.save_project_file(&root, &serde_json::to_string(&(path, text)).unwrap())
        };
        let file = root.join("ç ã é 😀.tex");
        save(&file)?;
        assert_eq!(std::fs::read_to_string(file)?, text);
        assert!(save(&root.join("../outside.tex")).is_err());
        Ok(())
    }
}
