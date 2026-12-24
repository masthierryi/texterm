//! Criar, mover e apagar arquivos em uma sessão.
//!
//! Ideia central: só quem hospeda numera as operações e dá identidade aos arquivos; os
//! outros pedem. A identidade não é o nome, e por isso renomear não separa ninguém do
//! texto que está escrevendo. Os caminhos usam `/`, também entre dois Windows. Entra:
//! um pedido. Sai: a mudança numerada, para todos.
use super::{
    Project, Server, boundary,
    guest::invalid,
    sync::Shared,
    transport::{Frame, FrameKind, Transport},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Command {
    Create {
        relative_path: String,
        #[serde(default)]
        overwrite: bool,
    },
    Rename {
        file_id: String,
        relative_path: String,
        #[serde(default)]
        overwrite: bool,
    },
    Move {
        file_id: String,
        relative_path: String,
        #[serde(default)]
        overwrite: bool,
    },
    Delete {
        file_id: String,
    },
}

#[derive(Default, Serialize, Deserialize)]
pub struct Listing {
    pub seq: u64,
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub assets: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
pub struct Change {
    pub seq: u64,
    pub file_id: String,
    pub relative_path: Option<String>,
    pub replaced: Option<String>,
}

impl Project {
    pub fn listing(&self) -> io::Result<Vec<u8>> {
        let mut files = BTreeMap::new();
        for id in self.sizes.keys() {
            if self.path(id).is_ok_and(|p| p.is_file()) {
                files.insert(id.clone(), boundary::portable(&self.meta.files[id])?);
            }
        }
        Ok(serde_json::to_vec(&Listing {
            assets: self
                .files
                .iter()
                .filter(|(key, _)| files.contains_key(*key))
                .map(|(key, blob)| (key.clone(), blob.hash.clone()))
                .collect(),
            seq: self.meta.seq,
            files,
        })?)
    }

    fn find(&self, path: &Path) -> Option<String> {
        self.meta
            .files
            .iter()
            .find(|(_, p)| p.as_path() == path)
            .map(|(k, _)| k.clone())
    }

    fn remove(&mut self, id: &str) {
        self.text.remove(id);
        self.files.remove(id);
        self.sizes.remove(id);
    }
}

// Prepara a exclusão na mesma pasta até que os metadados estejam gravados.
fn stage(path: &Path) -> io::Result<tempfile::TempPath> {
    let tmp = NamedTempFile::new_in(path.parent().unwrap())?.into_temp_path();
    fs::rename(path, &tmp)?;
    Ok(tmp)
}

impl Server {
    fn publish_change(&self, change: Change, gone: Option<Frame>) {
        self.source_changed();
        let frame = Frame {
            kind: FrameKind::FileOp,
            transfer_id: None,
            payload: serde_json::to_vec(&change).expect("serializable file change"),
        };
        // Inclui quem enviou. Uma confirmação direta poderia passar na frente do aviso
        // anterior de outro.
        let _ = self.events.send((0, Arc::new(frame)));
        if let Some(frame) = gone {
            let _ = self.events.send((0, Arc::new(frame)));
        }
    }

    pub fn file_op(&self, cmd: Command) -> io::Result<()> {
        let mut p = self.project.lock().unwrap();
        self.apply(&mut p, cmd, None)
    }

    fn apply(&self, p: &mut Project, cmd: Command, contents: Option<&[u8]>) -> io::Result<()> {
        let (source, relative_path, overwrite) = match cmd {
            Command::Create {
                relative_path,
                overwrite,
            } => (None, Some(relative_path), overwrite),
            Command::Move {
                file_id,
                relative_path,
                overwrite,
            }
            | Command::Rename {
                file_id,
                relative_path,
                overwrite,
            } => (Some(file_id), Some(relative_path), overwrite),
            Command::Delete { file_id } => (Some(file_id), None, false),
        };
        let old = source.as_deref().map(|id| p.path(id)).transpose()?;
        if let Some(old) = &old
            && !old.is_file()
        {
            return Err(io::ErrorKind::NotFound.into());
        }
        let target = relative_path
            .as_deref()
            .map(|name| {
                if !boundary::allowed(name, p.boundary.rc) || name.len() > 4096 {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                p.boundary.destination(Path::new(name))
            })
            .transpose()?;
        if let (Some(old), Some(new)) = (&old, &target)
            && (old == new || crate::project::tex(old) != crate::project::tex(new))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let replaced = relative_path
            .as_deref()
            .and_then(|name| p.find(Path::new(name)));
        if !overwrite && (replaced.is_some() || target.as_ref().is_some_and(|path| path.exists())) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let file_id = source.unwrap_or_else(|| yrs::uuid_v4().to_string());
        let mut next = p.meta.clone();
        let removed = if target.is_none() {
            Some(&file_id)
        } else {
            replaced.as_ref()
        };
        let gone = removed
            .filter(|id| p.text.contains_key(*id))
            .map(|id| super::sync::gone(id))
            .transpose()?;
        if let Some(id) = removed {
            next.files.remove(id);
            if next.main_id.as_ref() == Some(id) {
                next.main_id = None;
            }
            next.comments.retain(|c| c.file_id != *id);
            next.reviews.remove(id);
        }
        if let Some(name) = &relative_path {
            if next.main_id.is_none() && name.eq_ignore_ascii_case("main.tex") {
                next.main_id = Some(file_id.clone());
            }
            next.files.insert(file_id.clone(), name.into());
        }
        next.seq = next.seq.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
        next.validate()?;
        let bytes = contents.unwrap_or_default();
        let mut seeded = None;
        if old.is_none() {
            boundary::check_size(bytes.len() as u64, p.other_bytes(replaced.as_deref()))?;
            if target
                .as_ref()
                .is_some_and(|path| crate::project::tex(path))
            {
                seeded = Some(Shared::seed(&file_id, bytes)?);
            }
        }
        let victim = target.as_ref().or(old.as_ref()).unwrap();
        // Um destino que acabou de surgir precisa fazer falhar a gravação que não
        // substitui, mesmo que tenha aparecido depois da conferência. Só se preparam
        // trocas confirmadas.
        let backup = if target.is_none() || overwrite && victim.try_exists()? {
            Some(stage(victim)?)
        } else {
            None
        };
        let install = || -> io::Result<()> {
            if let Some(to) = &target {
                if let Some(from) = &old {
                    // O hard_link falha de uma vez se outro gravou com esse nome.
                    fs::hard_link(from, to)?;
                    if let Err(e) = fs::remove_file(from) {
                        fs::remove_file(to)?;
                        return Err(e);
                    }
                } else {
                    let mut temp = NamedTempFile::new_in(to.parent().unwrap())?;
                    temp.write_all(bytes)?;
                    temp.as_file().sync_all()?;
                    temp.persist_noclobber(to)?;
                }
            }
            Ok(())
        };
        let result = install().and_then(|()| {
            if let Err(e) = p.store.save(&next) {
                if let Some(to) = &target {
                    if let Some(from) = &old {
                        fs::rename(to, from)?;
                    } else {
                        fs::remove_file(to)?;
                    }
                }
                return Err(e);
            }
            Ok(())
        });
        if let Err(e) = result {
            if let Some(backup) = backup {
                let backup = backup.keep()?;
                fs::rename(backup, victim)?;
            }
            return Err(e);
        }
        p.meta = next;
        if let Some(id) = removed {
            p.remove(id);
        }
        if old.is_none() {
            p.sizes.insert(file_id.clone(), bytes.len() as u64);
            if let Some(file) = seeded {
                p.text.insert(file_id.clone(), file);
            } else {
                p.files
                    .insert(file_id.clone(), super::bundle::Blob::new(bytes.to_vec()));
            }
        }
        self.publish_change(
            Change {
                seq: p.meta.seq,
                file_id,
                relative_path,
                replaced,
            },
            gone,
        );
        Ok(())
    }

    // Só o canal privado do processo pai pode registrar uma aba local que já existe.
    pub fn open_text(&self, root: &Path, path: &Path) -> io::Result<String> {
        let mut p = self.project.lock().unwrap();
        let relative = local_name(root, path)?;
        let name = Path::new(&relative);
        let path = p.boundary.file(name)?;
        if !crate::project::tex(&path) || !path.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if let Some(id) = p.find(name)
            && p.text.contains_key(&id)
        {
            return Ok(id);
        }
        p.boundary.destination(name)?;
        let bytes = boundary::read(&path, p.other_bytes(None))?;
        let id = yrs::uuid_v4().to_string();
        let file = Shared::seed(&id, &bytes)?;
        let mut next = p.meta.clone();
        next.files.insert(id.clone(), name.to_owned());
        next.seq = next.seq.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
        p.store.save(&next)?;
        p.meta = next;
        p.sizes.insert(id.clone(), bytes.len() as u64);
        p.text.insert(id.clone(), file);
        self.publish_change(
            Change {
                seq: p.meta.seq,
                file_id: id.clone(),
                relative_path: Some(relative),
                replaced: None,
            },
            None,
        );
        Ok(id)
    }

    pub fn save_project_file(&self, root: &Path, data: &str) -> io::Result<()> {
        let (path, text): (PathBuf, String) = serde_json::from_str(data)?;
        let relative_path = local_name(root, &path)?;
        let mut p = self.project.lock().unwrap();
        let dest = p.boundary.destination(Path::new(&relative_path))?;
        if !dest.try_exists()? {
            return self.apply(
                &mut p,
                Command::Create {
                    relative_path,
                    overwrite: false,
                },
                Some(text.as_bytes()),
            );
        }
        if crate::project::tex(&dest) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let id = p.find(Path::new(&relative_path));
        boundary::check_size(text.len() as u64, p.other_bytes(id.as_deref()))?;
        crate::files::write_file(&dest, |file| file.write_all(text.as_bytes()))?;
        if let Some(id) = id {
            p.sizes.insert(id.clone(), text.len() as u64);
            p.files
                .insert(id, super::bundle::Blob::new(text.into_bytes()));
            self.source_changed();
        }
        Ok(())
    }
}

pub fn local_name(root: &Path, path: &Path) -> io::Result<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| io::ErrorKind::PermissionDenied)?;
    boundary::portable(relative)
}

pub async fn list_tree(socket: &mut impl Transport) -> io::Result<Listing> {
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
    let listing = Listing {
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
