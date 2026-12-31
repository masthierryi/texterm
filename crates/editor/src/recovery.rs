//! Gives back what was not saved if the program falls.
//!
//! The idea: one file for each window, with the text of each tab not saved yet, written
//! between two frames at most every 15 seconds, and only when something changed. On opening,
//! a file whose window no longer exists is offered back; the one of a live window is not
//! touched. On saving everything, it disappears. In: the documents with changes. Out:
//! recovered tabs.
use crate::editor::buffer::{BufferKind, DocumentBuffer, LineEnding};
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize)]
struct Entry<T> {
    path: Option<PathBuf>,
    kind: BufferKind,
    cursor: usize,
    text: T,
    #[serde(default)]
    line_ending: Option<LineEnding>,
}

// One file for each session, replaced at once, tells unnamed tabs apart even if they
// change place.
struct Session {
    path: PathBuf,
    _lock: File,
}

impl Session {
    fn claim(path: PathBuf) -> io::Result<Self> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(io::Error::other)?;
        Ok(Self { path, _lock: lock })
    }

    fn remove(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    fn write(&self, entries: &[Entry<Rope>]) -> io::Result<()> {
        if entries.is_empty() {
            return self.remove();
        }
        crate::files::write_data_file(&self.path, |out| {
            use serde::ser::{SerializeSeq, Serializer};
            // serde_json writes a piece for each `\` and end of line: straight to the file, a
            // text of 1 MiB took 242 ms.
            let mut out = io::BufWriter::new(out);
            let mut serializer = serde_json::Serializer::new(&mut out);
            let mut seq = serializer.serialize_seq(Some(entries.len()))?;
            for item in entries {
                seq.serialize_element(&Entry {
                    path: item.path.clone(),
                    kind: item.kind,
                    cursor: item.cursor,
                    text: item.text.to_string(),
                    line_ending: item.line_ending,
                })?;
            }
            seq.end()?;
            io::Write::flush(&mut out)
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path.with_extension("lock"));
    }
}

pub struct Recovery {
    session: Arc<Session>,
    mirror: Arc<Mutex<Vec<Entry<Rope>>>>,
    pending: Vec<(Session, Vec<Entry<String>>)>,
    due: Option<Instant>,
    /// Something in the mirror is not on the disk. The cursor alone does not count.
    changed: bool,
}

impl Recovery {
    pub fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut pending = Vec::new();
        for file in fs::read_dir(dir)? {
            let file = file?;
            let path = file.path();
            if !file.file_type()?.is_file() || path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            // Another open window may be the owner of this file.
            if let Ok(session) = Session::claim(path)
                && let Ok(data) = fs::read(&session.path)
                && let Ok(entries) = serde_json::from_slice::<Vec<Entry<String>>>(&data)
                && !entries.is_empty()
            {
                pending.push((session, entries));
            }
        }
        let name = tempfile::Builder::new()
            .prefix("session-")
            .tempfile_in(dir)?;
        let path = name.path().with_extension("json");
        Ok(Self {
            session: Arc::new(Session::claim(path)?),
            mirror: Default::default(),
            pending,
            due: None,
            changed: false,
        })
    }

    pub fn install_hook(&self) {
        let previous = std::panic::take_hook();
        let session = Arc::downgrade(&self.session);
        let mirror = self.mirror.clone();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(session) = session.upgrade()
                && let Ok(entries) = mirror.try_lock()
                && !entries.is_empty()
            {
                let _ = session.write(&entries);
            }
            previous(info);
        }));
    }

    pub fn pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn resolve(&mut self, buffers: &mut Vec<DocumentBuffer>, restore: bool) -> io::Result<()> {
        if restore {
            for (_, entries) in &mut self.pending {
                for entry in entries.drain(..) {
                    let mut path = entry.path;
                    if path.is_some() && buffers.iter().any(|b| b.path == path) {
                        path = None;
                    }
                    let saved = path
                        .as_ref()
                        .and_then(|p| fs::read_to_string(p).ok())
                        .unwrap_or_default();
                    let mut buffer = DocumentBuffer::new(path, entry.kind, &saved);
                    buffer.recover(&entry.text, entry.cursor, entry.line_ending);
                    if buffer.kind == BufferKind::Document
                        && !buffers[0].dirty
                        && buffers[0].path.is_none()
                    {
                        buffers[0] = buffer;
                    } else {
                        buffers.push(buffer);
                    }
                }
            }
            // The previous copies stay until the current one is on the disk.
            self.update(buffers, true)?;
        }
        while let Some((session, _)) = self.pending.last() {
            session.remove()?;
            self.pending.pop();
        }
        Ok(())
    }

    pub fn update(
        &mut self,
        buffers: &[DocumentBuffer],
        force: bool,
    ) -> io::Result<Option<Duration>> {
        let mut entries = self.mirror.lock().unwrap_or_else(|e| e.into_inner());
        let old_len = entries.len();
        // The copies of the rope share the memory of the editor until the next edit.
        let mut count = 0;
        for b in buffers.iter().filter(|b| b.dirty) {
            let line_ending = Some(b.line_ending());
            if let Some(entry) = entries.get_mut(count) {
                self.changed |= !entry.text.is_instance(b.rope())
                    || entry.path != b.path
                    || entry.kind != b.kind
                    || entry.line_ending != line_ending;
                if !entry.text.is_instance(b.rope()) {
                    entry.text = b.rope().clone();
                }
                if entry.path != b.path {
                    entry.path.clone_from(&b.path);
                }
                entry.cursor = b.cursor;
                entry.kind = b.kind;
                entry.line_ending = line_ending;
            } else {
                self.changed = true;
                entries.push(Entry {
                    path: b.path.clone(),
                    kind: b.kind,
                    cursor: b.cursor,
                    text: b.rope().clone(),
                    line_ending,
                });
            }
            count += 1;
        }
        entries.truncate(count);
        self.changed |= old_len > count;
        if entries.is_empty() {
            if self.due.is_some() {
                self.session.remove()?;
                self.due = None;
            }
            self.changed = false;
            return Ok(None);
        }
        if !self.changed {
            return Ok(None);
        }
        let now = Instant::now();
        let due = self.due.get_or_insert(now + PERIOD);
        if force || old_len > entries.len() || now >= *due {
            *due = now + PERIOD;
            self.session.write(&entries)?;
            self.changed = false;
            return Ok(None);
        }
        Ok(Some(due.saturating_duration_since(now)))
    }

    pub fn clean_exit(&self) {
        let _ = self.session.remove();
    }
}

#[test]
fn recovery_skips_live_sessions_and_preserves_empty_edits_and_untitled_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Recovery::open(dir.path()).unwrap();
    let mut buffers = vec![
        DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\n"),
        DocumentBuffer::new(None, BufferKind::Document, ""),
    ];
    buffers[0].replace(0..9, "");
    buffers[1].replace(0..0, "λ");
    assert_eq!(session.update(&buffers, false).unwrap(), Some(PERIOD));
    assert!(!session.session.path.exists());
    session.due = Some(Instant::now());
    session.update(&buffers, false).unwrap();
    assert!(!Recovery::open(dir.path()).unwrap().pending());
    drop(session);
    let mut next = Recovery::open(dir.path()).unwrap();
    assert!(next.pending());
    let mut tabs = vec![DocumentBuffer::new(None, BufferKind::Document, "")];
    next.resolve(&mut tabs, true).unwrap();
    assert_eq!(tabs.len(), 2);
    assert!(tabs.iter().all(|b| b.dirty && b.review_snapshot));
    assert_eq!(*tabs[1].rope(), "λ");
    assert_eq!(tabs[0].len(), 0);
    assert_eq!(tabs[0].line_ending(), LineEnding::Crlf);
    tabs[0].save_to(dir.path().join("saved.tex")).unwrap();
    next.update(&tabs, false).unwrap();
    drop(next);
    let mut next = Recovery::open(dir.path()).unwrap();
    assert_eq!(next.pending[0].1.len(), 1);
    next.resolve(&mut tabs, false).unwrap();
    next.update(&tabs, true).unwrap();
    next.clean_exit();
    drop(next);
    assert!(!Recovery::open(dir.path()).unwrap().pending());
}

#[test]
fn the_copy_is_written_only_when_something_changed() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Recovery::open(dir.path()).unwrap();
    let path = session.session.path.clone();
    let mut tabs = vec![DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂")];
    tabs[0].replace(0..1, "a");
    // Whether an update whose time has come writes the file.
    let mut writes = |tabs: &[DocumentBuffer]| {
        let _ = fs::remove_file(&path);
        session.due = Some(Instant::now());
        session.update(tabs, false).unwrap();
        path.exists()
    };
    assert!(writes(&tabs) && !writes(&tabs));
    tabs[0].move_to(3, false);
    assert!(!writes(&tabs));
    tabs[0].replace(0..0, "é");
    assert!(writes(&tabs) && !writes(&tabs));
    tabs[0].path = Some(dir.path().join("a.tex"));
    assert!(writes(&tabs) && !writes(&tabs));
    tabs.push(DocumentBuffer::new(None, BufferKind::Document, ""));
    tabs[1].replace(0..0, "λ");
    assert!(writes(&tabs) && !writes(&tabs));
    tabs.pop();
    assert!(writes(&tabs) && !writes(&tabs));
    // A folder in the place of the file: the write fails, and is tried again.
    let _ = fs::remove_file(&path);
    fs::create_dir(&path).unwrap();
    fs::write(path.join("inside"), "").unwrap();
    tabs[0].replace(0..0, "ã");
    session.due = Some(Instant::now());
    assert!(session.update(&tabs, false).is_err());
    fs::remove_dir_all(&path).unwrap();
    session.due = Some(Instant::now());
    session.update(&tabs, false).unwrap();
    assert!(path.exists());
}

#[test]
#[ignore = "Measures"]
fn recovery_speed() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Recovery::open(dir.path()).unwrap();
    let line = "A formação de \\textbf{palavras} em \\cite{silva2020}, com $x^2$ e 🙂.\n";
    for size in [16, 256, 600, 1024] {
        let text = line.repeat(size * 1024 / line.len());
        let mut tabs = vec![DocumentBuffer::new(None, BufferKind::Document, &text)];
        let mut times = Vec::new();
        for _ in 0..40 {
            tabs[0].replace(0..0, "a");
            let start = Instant::now();
            session.update(&tabs, true).unwrap();
            times.push(start.elapsed());
        }
        times.sort();
        let [median, high, worst] = [times[20], times[36], times[39]];
        println!("{size} KiB: {median:?}, 9 in 10 under {high:?}, worst {worst:?}");
    }
}
