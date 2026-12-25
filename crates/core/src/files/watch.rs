//! Avisa quando outro programa muda um arquivo do projeto.
//!
//! Ideia central: o sistema já sabe; pergunta-se a ele em vez de reler as pastas.
//! Uma rajada de avisos vira um só, porque um `git checkout` mexe em mil arquivos.
//! Entra: a pasta. Sai: um sinal, na próxima vez em que a tela perguntar.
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
    /// Observa todas as pastas dentro de `folder`, ou só ela.
    pub fn folder(
        folder: &Path,
        mode: RecursiveMode,
        wake: egui::Context,
        wanted: impl Fn(&Event) -> bool + Send + 'static,
    ) -> notify::Result<Self> {
        let (send, changes) = mpsc::channel();
        // Quem pediu pode ser a janela do PDF: é ela que acorda, e não a principal.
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

    /// Observa um arquivo pela pasta dele, porque salvar costuma trocar o arquivo.
    pub fn file(path: &Path, wake: egui::Context) -> notify::Result<Self> {
        let folder = path.parent().unwrap_or(Path::new("."));
        let name = path.file_name().map(ToOwned::to_owned);
        Self::folder(folder, RecursiveMode::NonRecursive, wake, move |event| {
            event.paths.iter().any(|p| p.file_name() == name.as_deref())
        })
    }

    /// Se algo mudou desde a última pergunta.
    pub fn changed(&self) -> bool {
        self.changes.try_iter().count() > 0
    }

    /// Tudo o que mudou desde a última pergunta.
    pub fn changed_paths(&self) -> impl Iterator<Item = PathBuf> {
        self.changes.try_iter().flatten()
    }
}
