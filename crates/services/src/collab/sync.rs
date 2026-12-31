//! SyncText v1: version, operation, the file_id with its u16 size in front (BE, UTF-8),
//! the GUID of the replica in the same way, and the body of the operation.
//!
//! The GUID tells a deleted and created again document from a replica that already
//! existed. Nobody sends paths. HELLO carries a v1 state vector. STATE gives back the
//! line ending, the vector of the server with its size in front and encode_diff_v1.
//! UPDATE and SAVE carry v1 differences; ACK, the merged vector. Pending deletions always
//! go, even if both vectors look equal.
//!
//! A Control LIST_TEXT request gives back a JSON map from the identifiers to the names
//! shown. Only registered texts enter the list. A name sent by a client is never looked
//! for on the disk.
use super::{Frame, FrameKind, Server, transport};
use crate::{
    editor::buffer::{BufferKind, DocumentBuffer},
    line_endings::normalize_source_lf,
    snippets::engine::Tabstops,
};
use ropey::Rope;
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use yrs::{
    StateVector,
    updates::{decoder::Decode, encoder::Encode},
};

pub const VERSION: u8 = 1;
const HELLO: u8 = 0;
const STATE: u8 = 1;
const UPDATE: u8 = 2;
const ACK: u8 = 3;
const GONE: u8 = 4;
const SAVE: u8 = 5;
const SAVE_FAILED: u8 = 6;
const DEBOUNCE: Duration = Duration::from_millis(250);
pub const BURST: u32 = 64;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn field<'a>(bytes: &mut &'a [u8]) -> io::Result<&'a str> {
    let (len, rest) = bytes.split_first_chunk::<2>().ok_or_else(invalid)?;
    let (field, rest) = rest
        .split_at_checked(u16::from_be_bytes(*len) as usize)
        .ok_or_else(invalid)?;
    *bytes = rest;
    std::str::from_utf8(field).map_err(|_| invalid())
}

pub struct Packet<'a> {
    op: u8,
    pub key: &'a str,
    guid: &'a str,
    body: &'a [u8],
}

impl<'a> Packet<'a> {
    pub fn parse(frame: &'a Frame) -> io::Result<Self> {
        let [VERSION, op, mut_body @ ..] = frame.payload.as_slice() else {
            return Err(invalid());
        };
        let mut body = mut_body;
        let key = field(&mut body)?;
        let guid = field(&mut body)?;
        if frame.kind != FrameKind::SyncText || key.is_empty() {
            return Err(invalid());
        }
        Ok(Self {
            op: *op,
            key,
            guid,
            body,
        })
    }
    pub fn hello(&self) -> bool {
        self.op == HELLO
    }
    pub fn saved(&self) -> Option<bool> {
        match self.op {
            ACK => Some(true),
            SAVE_FAILED => Some(false),
            _ => None,
        }
    }
}

pub fn read_request(frame: &Frame) -> bool {
    frame.payload.starts_with(&[VERSION, HELLO])
}

fn packet(
    op: u8,
    key: &str,
    guid: &str,
    body: &[u8],
    transfer_id: Option<u64>,
) -> io::Result<Frame> {
    let mut payload = vec![VERSION, op];
    for field in [key, guid] {
        payload.extend(
            u16::try_from(field.len())
                .map_err(|_| invalid())?
                .to_be_bytes(),
        );
        payload.extend(field.as_bytes());
    }
    payload.extend(body);
    if payload.len() > FrameKind::SyncText.limit() {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(Frame {
        kind: FrameKind::SyncText,
        transfer_id,
        payload,
    })
}

fn vector(bytes: &[u8]) -> io::Result<StateVector> {
    StateVector::decode_v1(bytes).map_err(|_| invalid())
}

pub struct Shared {
    pub buffer: DocumentBuffer,
    due: Option<Instant>,
}

impl Shared {
    pub fn seed(id: &str, bytes: &[u8]) -> io::Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, text);
        buffer.seed_shared_text(id)?;
        Ok(Self { buffer, due: None })
    }
    pub fn restore_reviews(&mut self, update: &mut Vec<u8>) -> io::Result<()> {
        let mut restored =
            DocumentBuffer::new(None, BufferKind::Document, &self.buffer.rope().to_string());
        restored.join_shared_text(self.id(), self.buffer.shared_crlf(), update)?;
        if normalize_source_lf(&restored.rope().to_string()).0
            == normalize_source_lf(&self.buffer.rope().to_string()).0
        {
            self.buffer = restored;
        } else {
            // The disk counts. Which of the occurrences of a stretch was edited is never
            // guessed.
            self.buffer.import_orphaned(&restored);
            *update = self.buffer.shared_diff(&StateVector::default());
        }
        Ok(())
    }
    fn id(&self) -> &str {
        self.buffer.shared_id().unwrap()
    }
    fn vector(&self) -> Vec<u8> {
        self.buffer.file_doc().unwrap().state_vector().encode_v1()
    }
    pub fn bytes(&self) -> Vec<u8> {
        let raw = self.buffer.rope().to_string();
        let (lf, _) = normalize_source_lf(&raw);
        let mut disk = String::new();
        if raw.starts_with('\u{feff}') {
            disk.push('\u{feff}');
        }
        if self.buffer.shared_crlf() {
            disk.push_str(&lf.replace('\n', "\r\n"));
        } else {
            disk.push_str(&lf);
        }
        disk.into_bytes()
    }
    fn flush(&mut self, boundary: &super::boundary::Boundary, relative: &Path) -> io::Result<()> {
        if self.due.is_none() {
            return Ok(());
        }
        let path = boundary.file(relative)?;
        let mut temp = NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)?;
        temp.write_all(&self.bytes())?;
        temp.as_file()
            .set_permissions(fs::metadata(&path)?.permissions())?;
        temp.as_file().sync_all()?;
        // Keeps the original intact during a lock violation of Windows. An attempt that
        // fails leaves the write marked for the next turn.
        for delay in [5, 15, 45, 0] {
            if boundary.file(relative)? != path || !path.is_file() {
                return Err(io::ErrorKind::NotFound.into());
            }
            match temp.persist(&path) {
                Ok(_) => {
                    self.due = None;
                    return Ok(());
                }
                Err(e)
                    if cfg!(windows)
                        && delay != 0
                        && matches!(e.error.raw_os_error(), Some(5 | 32 | 33)) =>
                {
                    temp = e.file;
                    std::thread::sleep(Duration::from_millis(delay));
                }
                Err(e) => return Err(e.error),
            }
        }
        unreachable!()
    }
}

pub fn gone(key: &str) -> io::Result<Frame> {
    packet(GONE, key, key, &[], None)
}

impl Server {
    pub fn list_text(&self) -> io::Result<Vec<u8>> {
        let p = self.project.lock().unwrap();
        let names: std::collections::BTreeMap<_, _> = p
            .text
            .keys()
            .filter(|key| p.path(key).is_ok_and(|path| path.is_file()))
            .map(|key| (key, &p.meta.files[key]))
            .collect();
        Ok(serde_json::to_vec(&names)?)
    }

    pub fn flush_text(&self, force: bool) -> io::Result<()> {
        let mut error = None;
        let mut project = self.project.lock().unwrap();
        let super::Project {
            text,
            meta,
            boundary,
            ..
        } = &mut *project;
        text.retain(|key, file| {
            if file.due.is_some_and(|due| force || due <= Instant::now()) {
                match file.flush(boundary, &meta.files[key]) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        if let Ok(frame) = gone(key) {
                            let _ = self.events.send((0, Arc::new(frame)));
                        }
                        return false;
                    }
                    Err(e) => {
                        file.due = Some(Instant::now() + Duration::from_secs(1));
                        error = Some(e);
                    }
                }
            }
            true
        });
        error.map_or(Ok(()), Err)
    }

    pub fn sync_text(
        &self,
        source: u64,
        subscriptions: &mut HashMap<String, String>,
        frame: &Frame,
        viewer: bool,
    ) -> io::Result<Frame> {
        let p = Packet::parse(frame)?;
        let mut project = self.project.lock().unwrap();
        let other = project.other_bytes(Some(p.key));
        let super::Project {
            text: files,
            meta,
            store,
            boundary,
            sizes,
            ..
        } = &mut *project;
        let gone = || packet(GONE, p.key, p.guid, &[], frame.transfer_id);
        let Some(file) = files.get_mut(p.key) else {
            return gone();
        };
        let relative = &meta.files[p.key];
        if !boundary.file(relative)?.is_file() {
            let deleted = packet(GONE, p.key, file.id(), &[], None)?;
            files.remove(p.key);
            let _ = self.events.send((source, Arc::new(deleted)));
            return gone();
        }
        if !p.guid.is_empty() && p.guid != file.id() {
            return gone();
        }
        if p.hello() {
            let state = vector(p.body)?;
            let sv = file.vector();
            let mut body = vec![u8::from(file.buffer.shared_crlf()) | (u8::from(viewer) << 1)];
            body.extend((sv.len() as u32).to_be_bytes());
            body.extend(sv);
            body.extend(file.buffer.shared_diff(&state));
            subscriptions.insert(p.key.to_owned(), file.id().to_owned());
            return packet(STATE, p.key, file.id(), &body, frame.transfer_id);
        }
        if viewer
            || !matches!(p.op, UPDATE | SAVE)
            || p.guid != file.id()
            || subscriptions.get(p.key).map(String::as_str) != Some(p.guid)
        {
            return Err(invalid());
        }
        // Checks the size of the merge before changing the replica that counts.
        let mut trial = DocumentBuffer::new(None, BufferKind::Document, "");
        trial.join_shared_text(
            file.id(),
            file.buffer.shared_crlf(),
            &file.buffer.shared_diff(&StateVector::default()),
        )?;
        trial.merge_shared_text(p.body, &mut None)?;
        let size = trial.rope().len_bytes() as u64
            + if file.buffer.rope().get_char(0) == Some('\u{feff}') {
                3
            } else {
                0
            };
        super::boundary::check_size(size, other)?;
        if trial.has_reviews() || meta.reviews.contains_key(p.key) {
            let update = trial.shared_diff(&StateVector::default());
            // Makes sure that who arrives now can still receive the whole STATE.
            if update.len()
                + trial.file_doc().unwrap().state_vector().encode_v1().len()
                + 11
                + p.key.len()
                + p.guid.len()
                > FrameKind::SyncText.limit()
            {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let mut next = meta.clone();
            next.reviews.insert(p.key.to_owned(), update);
            store.save(&next)?;
            meta.reviews = next.reviews;
        }
        let before = file.buffer.rope().clone();
        file.buffer.merge_shared_text(p.body, &mut None)?;
        sizes.insert(p.key.to_owned(), size);
        if !before.is_instance(file.buffer.rope()) {
            self.source_changed();
            file.due = Some(Instant::now() + DEBOUNCE);
        }
        let event = packet(UPDATE, p.key, file.id(), p.body, None)?;
        let _ = self.events.send((source, Arc::new(event)));
        let op = if p.op == SAVE && file.flush(boundary, relative).is_err() {
            SAVE_FAILED
        } else {
            ACK
        };
        packet(op, p.key, file.id(), &file.vector(), frame.transfer_id)
    }
}

pub fn subscribed(subscriptions: &HashMap<String, String>, frame: &Frame) -> bool {
    frame.kind != FrameKind::SyncText
        || Packet::parse(frame)
            .is_ok_and(|p| subscriptions.get(p.key).is_some_and(|guid| guid == p.guid))
}

/// A single plan of new attempts for each connection, however many tabs there are. Call
/// begin on every open ClientFile after each connection made.
#[derive(Default)]
pub struct Reconnect {
    attempts: u32,
    connected: Option<Instant>,
}

impl Reconnect {
    fn delay(&self) -> Duration {
        let cap = (250u64 << self.attempts.saturating_sub(1).min(7)).min(30_000);
        let mut random = [0; 4];
        let _ = getrandom::fill(&mut random);
        Duration::from_millis(cap / 2 + u64::from(u32::from_ne_bytes(random)) % (cap / 2 + 1))
    }

    pub async fn connect(
        &mut self,
        address: std::net::SocketAddr,
        project: &str,
        token: &str,
    ) -> io::Result<transport::WebSocketTransport> {
        if self
            .connected
            .take()
            .is_some_and(|since| since.elapsed() > Duration::from_secs(10))
        {
            self.attempts = 1;
        }
        if self.attempts > 0 {
            tokio::time::sleep(self.delay()).await;
        }
        self.attempts = self.attempts.saturating_add(1);
        let socket = tokio::time::timeout(
            Duration::from_secs(8),
            transport::WebSocketTransport::connect(address, project, token),
        )
        .await??;
        self.connected = Some(Instant::now());
        Ok(socket)
    }
}

/// One for each open editor. The connected FileDoc is the queue of who is without a
/// network, in memory: leaving the program without a connection loses what was not sent.
/// A fall never clears the document nor the unconfirmed revision, only the state of the
/// connection.
pub struct ClientFile {
    key: String,
    server: StateVector,
    seen: Option<Rope>,
    review_revision: u64,
    pub viewer: bool,
    ready: bool,
    dirty: bool,
    pending: Option<u64>,
    serial: u64,
}

impl ClientFile {
    pub fn new(key: String) -> Self {
        Self {
            key,
            server: StateVector::default(),
            seen: None,
            review_revision: 0,
            viewer: false,
            ready: false,
            dirty: false,
            pending: None,
            serial: 0,
        }
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn started(&self) -> bool {
        self.seen.is_some()
    }
    pub fn ready(&self) -> bool {
        self.ready
    }
    pub fn begin(&mut self, b: &DocumentBuffer) -> io::Result<Frame> {
        self.observe(b);
        self.ready = false;
        self.dirty |= self.pending.take().is_some();
        let sv = b.file_doc().map(|f| f.state_vector()).unwrap_or_default();
        packet(
            HELLO,
            &self.key,
            b.shared_id().unwrap_or_default(),
            &sv.encode_v1(),
            None,
        )
    }
    fn observe(&mut self, b: &DocumentBuffer) {
        if self.review_revision != b.review_revision() {
            self.review_revision = b.review_revision();
            self.dirty = true;
        }
        if self
            .seen
            .as_ref()
            .is_some_and(|old| !old.is_instance(b.rope()))
            || self.seen.is_none() && b.dirty
        {
            self.dirty = true;
        }
        self.seen = Some(b.rope().clone());
    }
    pub fn publish(&mut self, b: &DocumentBuffer, save: bool) -> io::Result<Option<Frame>> {
        self.observe(b);
        if !self.ready || b.shared_id().is_none() {
            return if save {
                Err(io::ErrorKind::NotConnected.into())
            } else {
                Ok(None)
            };
        }
        if !save && (!self.dirty || self.pending.is_some()) {
            return Ok(None);
        }
        self.serial += 1;
        let seq = if save { 0 } else { self.serial };
        let frame = packet(
            if save { SAVE } else { UPDATE },
            &self.key,
            b.shared_id().unwrap(),
            &b.shared_diff(&self.server),
            Some(seq),
        )?;
        self.pending = Some(seq);
        self.dirty = false;
        Ok(Some(frame))
    }
    /// Gives back true when the server no longer owns this tab. A pending edit stays in
    /// the editor, now in an unnamed and unsaved draft.
    pub fn receive(
        &mut self,
        b: &mut DocumentBuffer,
        stops: &mut Option<Tabstops>,
        frame: &Frame,
    ) -> io::Result<bool> {
        let p = Packet::parse(frame)?;
        if p.key != self.key {
            return Err(invalid());
        }
        self.observe(b);
        if p.op == GONE {
            b.detach_shared_text();
            if self.dirty || self.pending.is_some() || b.dirty {
                b.path = None;
                b.dirty = true;
            }
            self.ready = false;
            return Ok(true);
        }
        if p.guid.is_empty() || b.shared_id().is_some_and(|id| id != p.guid) {
            return Err(invalid());
        }
        match p.op {
            STATE => {
                let (crlf, rest) = p.body.split_first().ok_or_else(invalid)?;
                self.viewer = crlf & 2 != 0;
                let (size, rest) = rest.split_first_chunk::<4>().ok_or_else(invalid)?;
                let (sv, diff) = rest
                    .split_at_checked(u32::from_be_bytes(*size) as usize)
                    .ok_or_else(invalid)?;
                self.server = vector(sv)?;
                if b.shared_id().is_some() {
                    b.merge_shared_text(diff, stops)?;
                } else {
                    b.join_shared_text(p.guid, crlf & 1 != 0, diff)?;
                    self.dirty = b.dirty;
                }
                self.ready = true;
            }
            UPDATE if self.ready => b.merge_shared_text(p.body, stops)?,
            ACK | SAVE_FAILED if self.ready => {
                self.server = vector(p.body)?;
                if self.pending == frame.transfer_id {
                    self.pending = None;
                    self.dirty |= p.op == SAVE_FAILED;
                }
            }
            _ => return Err(invalid()),
        }
        self.seen = Some(b.rope().clone());
        Ok(false)
    }
}
