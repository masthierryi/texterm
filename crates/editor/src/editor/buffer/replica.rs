//! The copy of a document that takes part in a session.
//!
//! The idea: the document owns the replica, so changing the name of the file does not
//! change its identity, nor what can be undone, nor the comments. A local edit becomes an
//! operation of Yrs; one that arrives becomes a common edit, without touching the cursor.
//! In: edits of one side. Out: the same, on the other.
use super::{DocumentBuffer, LineEnding, MutationOrigin, Replacement};
use crate::editor::heights::HeightMap;
use crate::line_endings::{OffsetMap, normalize_source_lf};
use crate::snippets::engine::Tabstops;
use ropey::Rope;
use std::collections::HashSet;
use std::io;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex};
use yrs::types::Delta;
use yrs::updates::decoder::Decode;
use yrs::{
    Any, ClientID, Doc, Observable, OffsetKind, Options, Out, ReadTxn, StateVector, Text, TextRef,
    Transact, UndoManager, Update,
};

mod anchors;
mod reviews;
pub use reviews::Thread;
#[cfg(test)]
mod tests;

/// A name shown to the others: short and without control characters.
pub fn author_name(name: &str) -> String {
    let text: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
        .take(24)
        .collect();
    if text.trim().is_empty() {
        "Guest".into()
    } else {
        text.trim().to_owned()
    }
}

const LOCAL_TEXT_ORIGIN: &str = "texterm.local.text";
const REMOTE_ORIGIN: &str = "texterm.remote";
const BASELINE_ORIGIN: &str = "texterm.baseline";

/// A random 128-bit UUID, given once by who writes.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FileId(yrs::Uuid);

/// In this protocol in memory, only FileDoc::diff produces updates. The key of the file
/// and the text go together from one replica to another.
pub struct FileUpdate {
    file_id: FileId,
    bytes: Vec<u8>,
}

/// The normalization only removes characters (the BOM and the CR of CRLF). Equal sizes
/// mean equal positions, also outside ASCII.
pub(super) struct Positions {
    map: Option<OffsetMap>,
    len: usize,
}

impl Positions {
    pub(super) fn source(&self, editor: usize) -> Option<usize> {
        match &self.map {
            Some(map) => map.from_editor_char_offset(editor),
            None => (editor <= self.len).then_some(editor),
        }
    }

    fn editor(&self, source: usize) -> Option<usize> {
        match &self.map {
            Some(map) => map.to_editor_char_offset(source),
            None => (source <= self.len).then_some(source),
        }
    }
}

// Refuses even a random coincidence between live replicas of this process.
static CLIENTS: LazyLock<Mutex<HashSet<ClientID>>> = LazyLock::new(Mutex::default);
struct LiveClient(ClientID);
impl LiveClient {
    fn acquire() -> Self {
        let mut clients = CLIENTS.lock().unwrap();
        loop {
            let id = ClientID::random();
            if clients.insert(id) {
                return Self(id);
            }
        }
    }
}
impl Drop for LiveClient {
    fn drop(&mut self) {
        CLIENTS.lock().unwrap().remove(&self.0);
    }
}

#[derive(Default)]
pub(super) struct Binding(pub(super) Option<Box<FileDoc>>);

// A provisional figure and the copies to go back clone the document. A copy can never
// have another way to the live document.
impl Clone for Binding {
    fn clone(&self) -> Self {
        Self::default()
    }
}

pub struct FileDoc {
    file_id: FileId,
    ending: LineEnding,
    // Position in characters with LF <-> byte in UTF-8 at the root of the text.
    lf: Rope,
    undo: UndoManager,
    pending: Arc<Mutex<Vec<Vec<Delta>>>>,
    text: TextRef,
    comments: yrs::MapRef,
    review_revision: u64,
    doc: Doc,
    _client: LiveClient,
}

impl FileDoc {
    /// Only for who hosts or writes. The others are born from a difference, even if they
    /// have the same file on the disk.
    #[cfg(any(test, feature = "testing"))]
    pub fn from_disk_seed(buffer: &DocumentBuffer) -> Self {
        Self::seed(buffer, FileId(yrs::uuid_v4()))
    }

    fn seed(buffer: &DocumentBuffer, id: FileId) -> Self {
        let (lf, _) = normalize_source_lf(&buffer.rope().to_string());
        let mut file = Self::empty_for_client(id, buffer.line_ending());
        file.edit(
            MutationOrigin::ExternalReload,
            0..0,
            &lf,
            buffer.line_ending(),
        );
        file
    }

    pub fn empty_for_client(file_id: FileId, ending: LineEnding) -> Self {
        let client = LiveClient::acquire();
        let mut options = Options::with_guid_and_client_id(file_id.0.clone(), client.0);
        options.offset_kind = OffsetKind::Bytes;
        let doc = Doc::with_options(options);
        let text = doc.get_or_insert_text("text");
        let comments = doc.get_or_insert_map("comments");
        let mut undo = UndoManager::new();
        undo.expand_scope(&doc, &text);
        undo.include_origin(LOCAL_TEXT_ORIGIN);

        let pending = Arc::new(Mutex::new(Vec::new()));
        let queue = pending.clone();
        text.observe("texterm.buffer", move |txn, event| {
            // Who observes never goes back to the document nor touches the editor.
            if txn.origin() != Some(&LOCAL_TEXT_ORIGIN.into())
                && txn.origin() != Some(&BASELINE_ORIGIN.into())
            {
                queue.lock().unwrap().push(event.delta(txn).to_vec());
            }
        });
        Self {
            file_id,
            ending,
            lf: Rope::new(),
            undo,
            pending,
            text,
            comments,
            review_revision: 0,
            doc,
            _client: client,
        }
    }

    pub fn file_id(&self) -> &FileId {
        &self.file_id
    }

    pub fn line_ending(&self) -> LineEnding {
        self.ending
    }

    pub fn attach(self, buffer: &mut DocumentBuffer) -> io::Result<()> {
        if buffer.binding.0.is_some()
            || self.lf != normalize_source_lf(&buffer.rope().to_string()).0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "buffer already bound or text differs",
            ));
        }
        buffer.undo_stack.clear();
        buffer.redo_stack.clear();
        buffer.typing = None;
        buffer.line_ending = self.ending;
        buffer.binding.0 = Some(Box::new(self));
        Ok(())
    }

    pub fn state_vector(&self) -> StateVector {
        self.doc.transact().state_vector()
    }

    pub fn diff(&self, state: &StateVector) -> FileUpdate {
        FileUpdate {
            file_id: self.file_id.clone(),
            bytes: self.doc.transact().encode_diff_v1(state),
        }
    }

    pub(super) fn checkpoint(&mut self) {
        self.undo.reset();
    }

    fn assert_idle(&self) {
        debug_assert!(self.doc.try_transact().is_ok(), "reentrant FileDoc write");
    }

    pub(super) fn edit(
        &mut self,
        origin: MutationOrigin,
        range: Range<usize>,
        text: &str,
        ending: LineEnding,
    ) {
        self.ending = ending;
        let tag = match origin {
            MutationOrigin::ExternalReload | MutationOrigin::Recovery => BASELINE_ORIGIN,
            _ => LOCAL_TEXT_ORIGIN,
        };
        let start = u32::try_from(self.lf.char_to_byte(range.start)).unwrap();
        let end = u32::try_from(self.lf.char_to_byte(range.end)).unwrap();
        self.assert_idle();
        {
            let mut txn = self
                .doc
                .try_transact_mut_with(tag)
                .expect("exclusive FileDoc write");
            if end > start {
                self.text.remove_range(&mut txn, start, end - start);
            }
            if !text.is_empty() {
                self.text.insert(&mut txn, start, text);
            }
        }
        self.lf.remove(range.clone());
        self.lf.insert(range.start, text);
    }
}

/// Joins neighboring insertions and deletions in replacements, at the positions from
/// before the transaction. Applies from right to left, and the positions stay valid.
#[derive(Default)]
struct Splice {
    bytes: Range<usize>,
    text: String,
}

fn splices(delta: &[Delta]) -> Vec<Splice> {
    let mut edits = Vec::new();
    let mut edit = Splice::default();
    for op in delta {
        match op {
            Delta::Retain(n, _) => {
                let at = edit.bytes.end + *n as usize;
                if !edit.bytes.is_empty() || !edit.text.is_empty() {
                    edits.push(edit);
                }
                edit = Splice {
                    bytes: at..at,
                    text: String::new(),
                };
            }
            Delta::Deleted(n) => edit.bytes.end += *n as usize,
            Delta::Inserted(Out::Any(Any::String(s)), _) => edit.text.push_str(s),
            Delta::Inserted(..) => unreachable!("text root accepts only plain text"),
        }
    }
    if !edit.bytes.is_empty() || !edit.text.is_empty() {
        edits.push(edit);
    }
    edits
}

impl DocumentBuffer {
    pub fn seed_shared_text(&mut self, id: &str) -> io::Result<()> {
        FileDoc::seed(self, FileId(id.into())).attach(self)
    }

    pub fn shared_id(&self) -> Option<&str> {
        self.file_doc().map(|f| f.file_id.0.as_ref())
    }

    pub fn shared_crlf(&self) -> bool {
        matches!(self.line_ending(), LineEnding::Crlf)
    }

    pub fn shared_diff(&self, state: &StateVector) -> Vec<u8> {
        self.file_doc().unwrap().diff(state).bytes
    }

    pub fn merge_shared_text(
        &mut self,
        bytes: &[u8],
        stops: &mut Option<Tabstops>,
    ) -> io::Result<()> {
        let file_id = self
            .file_doc()
            .ok_or(io::ErrorKind::NotConnected)?
            .file_id
            .clone();
        self.apply_remote(
            &FileUpdate {
                file_id,
                bytes: bytes.to_vec(),
            },
            stops,
            None,
        )
    }

    pub fn detach_shared_text(&mut self) {
        self.binding.0 = None;
    }

    // Fills an empty replica before tying it to an open editor. A second CRDT is never
    // seeded with the local copy, not even in the process that hosts.
    pub fn join_shared_text(&mut self, guid: &str, crlf: bool, bytes: &[u8]) -> io::Result<()> {
        let mut peer = Self::new(None, super::BufferKind::Document, "");
        let ending = if crlf {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        };
        FileDoc::empty_for_client(FileId(guid.into()), ending).attach(&mut peer)?;
        peer.merge_shared_text(bytes, &mut None)?;
        let local = self
            .dirty
            .then(|| normalize_source_lf(&self.rope().to_string()).0);
        let seed = peer.rope().to_string();
        let bom = self.rope().get_char(0) == Some('\u{feff}');
        self.detach_shared_text();
        self.line_ending = ending;
        if self.rope().slice(usize::from(bom)..) != seed {
            self.apply_edit(
                usize::from(bom)..self.len(),
                Replacement::Text(&seed),
                MutationOrigin::Remote,
            );
        }
        peer.binding.0.take().unwrap().attach(self)?;
        self.dirty = false;
        if let Some(local) = local {
            let seed = normalize_source_lf(&seed).0;
            if seed != local {
                // Keeps the shared anchors outside the stretch changed here.
                let start = seed
                    .chars()
                    .zip(local.chars())
                    .take_while(|(a, b)| a == b)
                    .count();
                let tail = seed
                    .chars()
                    .rev()
                    .zip(local.chars().rev())
                    .take(seed.chars().count().min(local.chars().count()) - start)
                    .take_while(|(a, b)| a == b)
                    .count();
                let text: String = local
                    .chars()
                    .skip(start)
                    .take(local.chars().count() - start - tail)
                    .collect();
                let map = self.positions();
                self.replace(
                    map.editor(start).unwrap()..map.editor(seed.chars().count() - tail).unwrap(),
                    &text,
                );
            }
        }
        Ok(())
    }

    pub fn local_offsets(&self) -> (usize, Option<usize>) {
        let map = self.positions();
        (
            map.source(self.cursor).unwrap_or_default(),
            self.selection.and_then(|i| map.source(i)),
        )
    }
    pub fn remote_offsets(
        &self,
        cursor: usize,
        selection: Option<usize>,
    ) -> (usize, Option<usize>) {
        let map = self.positions();
        let clamp = |i: usize| {
            if i >= self.len() {
                self.len()
            } else {
                map.editor(i).unwrap_or(self.len()).min(self.len())
            }
        };
        (clamp(cursor), selection.map(clamp))
    }
    pub(super) fn positions(&self) -> Positions {
        let len = self.len();
        let identity = self
            .file_doc()
            .is_some_and(|file| file.lf.len_chars() == len);
        Positions {
            map: (!identity).then(|| normalize_source_lf(&self.rope().to_string()).1),
            len,
        }
    }

    pub fn file_doc(&self) -> Option<&FileDoc> {
        self.binding.0.as_deref()
    }

    /// Applies a v1 difference of another FileDoc with the same identity.
    pub fn apply_remote(
        &mut self,
        update: &FileUpdate,
        stops: &mut Option<Tabstops>,
        heights: Option<&mut HeightMap>,
    ) -> io::Result<()> {
        let Some(file) = self.file_doc().filter(|f| f.file_id == update.file_id) else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "wrong file_id"));
        };
        let update = Update::decode_v1(&update.bytes).map_err(io::Error::other)?;
        file.assert_idle();
        let anchors = anchors::Anchors::capture(self, file, stops.as_ref());
        let result = {
            let mut txn = file
                .doc
                .try_transact_mut_with(REMOTE_ORIGIN)
                .expect("exclusive FileDoc write");
            txn.apply_update(update)
        };
        self.drain_changes(MutationOrigin::Remote, heights, Some((anchors, stops)));
        result.map_err(io::Error::other)
    }

    pub(super) fn replay_history(&mut self, origin: MutationOrigin) {
        let file = self.binding.0.as_mut().unwrap();
        file.assert_idle();
        if origin == MutationOrigin::Undo {
            file.undo.undo_blocking();
        } else {
            file.undo.redo_blocking();
        }
        self.drain_changes(origin, None, None);
    }

    fn drain_changes(
        &mut self,
        origin: MutationOrigin,
        heights: Option<&mut HeightMap>,
        mut session: Option<(anchors::Anchors, &mut Option<Tabstops>)>,
    ) {
        let file = self.file_doc().unwrap();
        file.assert_idle();
        let batches = std::mem::take(&mut *file.pending.lock().unwrap());
        let mut first = usize::MAX;
        let folded = !self.collapsed.is_empty();
        for batch in batches {
            let edits = splices(&batch);
            let map = session
                .as_mut()
                .and_then(|(a, _)| a.positions.take())
                .unwrap_or_else(|| self.positions());
            for edit in edits.into_iter().rev() {
                if let Some((anchors, _)) = &mut session {
                    anchors.deleted(&edit.bytes);
                }
                let lf = &self.file_doc().unwrap().lf;
                let start = lf.byte_to_char(edit.bytes.start);
                let end = lf.byte_to_char(edit.bytes.end);
                let range = map.editor(start).unwrap()..map.editor(end).unwrap();
                first = first.min(self.rope().char_to_line(range.start));
                self.apply_edit(range, Replacement::Text(&edit.text), origin);
                let lf = &mut self.binding.0.as_mut().unwrap().lf;
                lf.remove(start..end);
                lf.insert(start, &edit.text);
            }
        }
        if first != usize::MAX {
            self.typing = None;
            self.fold_cache = None;
            if let Some((anchors, stops)) = session {
                anchors.restore(self, stops);
            }
            if folded {
                let folds = self.cached_folds();
                self.collapsed.retain(|line| folds.contains_key(line));
                first = 0;
            }
            if let Some(map) = heights {
                map.invalidate_from(first, self.rope().len_lines());
            }
        }
    }
}
