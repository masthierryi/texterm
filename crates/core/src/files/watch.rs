//! Tells when another program changes a file of the project.
//!
//! The idea: the system already knows; it is asked instead of reading the folders again.
//! A burst of notices becomes one, because a `git checkout` touches a thousand files. In:
//! the folder. Out: a signal, the next time the screen asks.
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
};

pub struct FileWatch {
    _watcher: RecommendedWatcher,
    changes: Receiver<Vec<PathBuf>>,
}

impl FileWatch {
    /// Watches all the folders inside `folder`, or only it.
    pub fn folder(
        folder: &Path,
        mode: RecursiveMode,
        wake: egui::Context,
        wanted: impl Fn(&Event) -> bool + Send + 'static,
    ) -> notify::Result<Self> {
        let (send, changes) = mpsc::channel();
        // Who asked may be the PDF window: that is the one that wakes, and not the main
        // one.
        let window = wake.viewport_id();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            if let Ok(event) = event
                && !event.kind.is_access()
                && wanted(&event)
            {
                let _ = send.send(event.paths);
                wake.request_repaint_of(window);
            }
        })?;
        watcher.watch(folder, mode)?;
        Ok(Self {
            _watcher: watcher,
            changes,
        })
    }

    /// Watches a file through its folder, because saving usually replaces the file.
    pub fn file(path: &Path, wake: egui::Context) -> notify::Result<Self> {
        let folder = path.parent().unwrap_or(Path::new("."));
        let name = path.file_name().map(ToOwned::to_owned);
        Self::folder(folder, RecursiveMode::NonRecursive, wake, move |event| {
            event.paths.iter().any(|p| p.file_name() == name.as_deref())
        })
    }

    /// Whether something changed since the last question.
    pub fn changed(&self) -> bool {
        self.changes.try_iter().count() > 0
    }

    /// Everything that changed since the last question.
    pub fn changed_paths(&self) -> impl Iterator<Item = PathBuf> {
        self.changes.try_iter().flatten()
    }
}
