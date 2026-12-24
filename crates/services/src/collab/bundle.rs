//! Compila um projeto da sessão e distribui o resultado.
//!
//! Ideia central: o que se compila é uma cópia congelada, e é essa que foi aprovada; a
//! pasta viva pode mudar entre o sim e o TeX. Os arquivos vão pela rede com o seu
//! SHA-256 por nome, e quem já tem um não o pede. Entra: o pedido de alguém. Sai: o PDF
//! e o mapa, para todos.
use super::{
    Frame, FrameKind, Project, Server, boundary,
    storage::{BundleKind, Storage},
    transport,
};
use crate::files::sha256_hex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    fs, io,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

// Virtual prefix keeps host paths out of the SyncTeX bundle.
pub const SAVED_ROOT: &str = "/texterm-saved";

#[derive(Clone)]
pub struct Blob {
    pub hash: String,
    pub data: Arc<Vec<u8>>,
}
impl Blob {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            hash: sha256_hex(&bytes),
            data: Arc::new(bytes),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PdfReady {
    pub pdf_hash: String,
    pub synctex_hash: String,
    pub build_version: u64,
    pub source_snapshot_seq: u64,
    pub root_prefix: String,
}

#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub main: String,
    pub sources: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
pub enum Notice {
    PdfReady(PdfReady),
    SourceChanged(u64),
}
impl Notice {
    pub fn frame(&self) -> Frame {
        Frame {
            kind: FrameKind::Control,
            transfer_id: None,
            payload: serde_json::to_vec(self).unwrap(),
        }
    }
}

pub struct Published {
    pub ready: PdfReady,
    pub manifest: Arc<Vec<u8>>,
    pub objects: BTreeMap<String, Arc<Vec<u8>>>,
}

struct Job {
    workspace: Option<std::path::PathBuf>,
    main: String,
    files: BTreeMap<String, Arc<Vec<u8>>>,
    store: Storage,
    seq: u64,
    rc: Vec<(String, String)>,
}
impl Job {
    fn capture(p: &Project, seq: u64) -> io::Result<Self> {
        let mut files = BTreeMap::new();
        let mut rc = Vec::new();
        for id in p.sizes.keys() {
            let path = &p.meta.files[id];
            let name = boundary::portable(path)?;
            if !p.path(id)?.is_file() || !boundary::allowed(&name, p.boundary.rc) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let bytes = if let Some(blob) = p.files.get(id) {
                blob.data.clone()
            } else {
                Arc::new(p.fetch(id)?)
            };
            if path.file_name().is_some_and(|n| {
                n.eq_ignore_ascii_case("latexmkrc") || n.eq_ignore_ascii_case(".latexmkrc")
            }) {
                rc.push((name.clone(), sha256_hex(&bytes)));
            }
            files.insert(name, bytes);
        }
        let main = p
            .meta
            .main_id
            .as_ref()
            .and_then(|id| p.meta.files.get(id))
            .map(|path| boundary::portable(path))
            .transpose()?
            .filter(|name| files.contains_key(name))
            .or_else(|| {
                files
                    .iter()
                    .filter(|(name, _)| crate::project::tex(std::path::Path::new(name)))
                    .min_by_key(|(name, bytes)| {
                        let document = std::str::from_utf8(bytes).is_ok_and(|s| {
                            s.lines().any(|l| {
                                l.trim_start_matches('\u{feff}')
                                    .trim_start()
                                    .starts_with(r"\documentclass")
                            })
                        });
                        (
                            !name.eq_ignore_ascii_case("main.tex"),
                            !document,
                            name.matches('/').count(),
                        )
                    })
                    .map(|(name, _)| name.clone())
            })
            .ok_or(io::ErrorKind::InvalidInput)?;
        rc.sort();
        Ok(Self {
            workspace: p.isolated.then(|| p.boundary.root.clone()),
            main,
            files,
            seq,
            store: p.store.clone(),
            rc,
        })
    }

    fn saved(
        self,
        root: &std::path::Path,
        main: String,
        revision: &crate::compiler::build_state::Revision,
        cap: u64,
    ) -> io::Result<Published> {
        use std::io::{BufRead, Write};
        let snapshots = revision.sources()?;
        let mut objects = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for name in self.files.keys() {
            let path = root.join(name);
            if crate::project::tex(&path)
                && let Some(source) = snapshots.get(&path)
            {
                let key = sha256_hex(source.text.as_bytes());
                objects.insert(key.clone(), Arc::new(source.text.as_bytes().to_vec()));
                sources.insert(name.clone(), key);
            }
        }
        if !sources.contains_key(&main) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (pdf, map) = crate::compiler::build_state::checked_pair(
            revision.pdf(),
            revision.dir.join("synctex.gz"),
            cap,
        )?;
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let stream = io::BufReader::new(flate2::read::GzDecoder::new(map.as_slice()));
        for line in stream.split(b'\n') {
            let line = line?;
            if let Some(input) = line.strip_prefix(b"Input:") {
                let Some((tag, path)) = std::str::from_utf8(input)
                    .ok()
                    .and_then(|s| s.trim_end().split_once(':'))
                else {
                    continue;
                };
                let Ok(relative) = crate::tex_paths::guest_relative(
                    root,
                    &revision.main,
                    &root.to_string_lossy(),
                    path,
                ) else {
                    continue;
                };
                if let Ok(name) = boundary::portable(&relative)
                    && sources.contains_key(&name)
                {
                    writeln!(out, "Input:{tag}:{SAVED_ROOT}/{name}")?;
                }
            } else {
                out.write_all(&line)?;
                out.write_all(b"\n")?;
            }
        }
        let map = out.finish()?;
        self.store.put_bundle(BundleKind::Pdf, &pdf)?;
        self.store.put_bundle(BundleKind::SyncTex, &map)?;
        let ready = PdfReady {
            pdf_hash: sha256_hex(&pdf),
            synctex_hash: sha256_hex(&map),
            build_version: 0,
            source_snapshot_seq: self.seq,
            root_prefix: SAVED_ROOT.into(),
        };
        objects.insert(ready.pdf_hash.clone(), Arc::new(pdf));
        objects.insert(ready.synctex_hash.clone(), Arc::new(map));
        Ok(Published {
            ready,
            objects,
            manifest: Arc::new(serde_json::to_vec(&Manifest { main, sources })?),
        })
    }

    fn run(self, version: u64, policy: super::Policy) -> io::Result<Published> {
        // Preserve the allowlisted, immutable compile snapshot. An isolated
        // host keeps even this scratch work on the session volume.
        let dir = if let Some(workspace) = self.workspace {
            let scratch =
                crate::files::paths::confined_path(&workspace, std::path::Path::new(".texterm"))?;
            fs::create_dir_all(&scratch)?;
            tempfile::tempdir_in(scratch)?
        } else {
            tempfile::tempdir()?
        };
        let root = dir.path();
        let local = |name: &str| {
            root.join(
                std::path::Path::new(name)
                    .components()
                    .collect::<std::path::PathBuf>(),
            )
        };
        let mut sources = BTreeMap::new();
        let mut objects = BTreeMap::new();
        for (name, bytes) in self.files {
            let path = local(&name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, &*bytes)?;
            if crate::project::tex(&path) {
                let key = sha256_hex(&bytes);
                objects.insert(key.clone(), bytes);
                sources.insert(name, key);
            }
        }
        let main = crate::tex_paths::resolve_root(root, &local(&self.main))?;
        let relative = boundary::portable(
            main.strip_prefix(root.canonicalize()?)
                .map_err(io::Error::other)?,
        )?;
        if !sources.contains_key(&relative) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let main = local(&relative);
        let (pdf, map) = crate::compiler::runner::host_compile(
            &main,
            policy.allow_latexmkrc,
            policy.timeout(),
            policy.cap(),
        )?;
        self.store.put_bundle(BundleKind::Pdf, &pdf)?;
        self.store.put_bundle(BundleKind::SyncTex, &map)?;
        let ready = PdfReady {
            pdf_hash: sha256_hex(&pdf),
            synctex_hash: sha256_hex(&map),
            build_version: version,
            source_snapshot_seq: self.seq,
            root_prefix: root.to_string_lossy().replace('\\', "/"),
        };
        objects.insert(ready.pdf_hash.clone(), Arc::new(pdf));
        objects.insert(ready.synctex_hash.clone(), Arc::new(map));
        let manifest = Arc::new(serde_json::to_vec(&Manifest {
            main: relative,
            sources,
        })?);
        Ok(Published {
            ready,
            manifest,
            objects,
        })
    }
}

impl Server {
    pub fn source_changed(&self) {
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self
            .events
            .send((0, Arc::new(Notice::SourceChanged(seq).frame())));
    }

    pub fn fetch_blob(&self, cmd: &str, key: &str) -> io::Result<Arc<Vec<u8>>> {
        match cmd {
            "GET_TEXT" => self.project.lock().unwrap().fetch(key).map(Arc::new),
            "GET_ASSET" => {
                let p = self.project.lock().unwrap();
                let (id, blob) = p
                    .files
                    .iter()
                    .find(|(_, b)| b.hash == key)
                    .ok_or(io::ErrorKind::NotFound)?;
                if !p.path(id)?.is_file() {
                    return Err(io::ErrorKind::NotFound.into());
                }
                Ok(blob.data.clone())
            }
            _ => {
                let state = self.compiles.lock().unwrap();
                let build = state.latest.as_ref().ok_or(io::ErrorKind::NotFound)?;
                if cmd == "GET_BUILD" {
                    if key == build.ready.build_version.to_string() {
                        return Ok(build.manifest.clone());
                    }
                    return Err(io::ErrorKind::NotFound.into());
                }
                build
                    .objects
                    .get(key)
                    .cloned()
                    .ok_or(io::ErrorKind::NotFound.into())
            }
        }
    }

    // Each session can have just one request queued. The permit survives the
    // connection and stays with the worker until the process tree has exited.
    // Only the GUI parent's private pipe can announce a local generation.
    // Never take a cache path, command or source payload from the network.
    pub async fn publish_saved(
        self: Arc<Self>,
        main: std::path::PathBuf,
        id: String,
    ) -> io::Result<()> {
        if !self.policy.host_compile || !self.policy.stdio {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let permit = self.flight.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let (root, job) = {
                let project = self.project.lock().unwrap();
                (
                    project.boundary.root.canonicalize()?,
                    Job::capture(&project, self.sequence.load(Ordering::SeqCst))?,
                )
            };
            let main = main.canonicalize()?;
            let name = boundary::portable(main.strip_prefix(&root).map_err(io::Error::other)?)?;
            if !job.files.contains_key(&name) || !crate::project::tex(&main) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let revision = crate::compiler::build_state::Revision::open(&main)
                .filter(|rev| rev.dir.ends_with(&id) && id.starts_with("pair-"))
                .ok_or(io::ErrorKind::NotFound)?;
            let published = job.saved(&root, name, &revision, self.policy.cap())?;
            self.broadcast_build(published);
            Ok(())
        })
        .await?
    }

    fn broadcast_build(&self, mut published: Published) {
        let mut state = self.compiles.lock().unwrap();
        state.version += 1;
        published.ready.build_version = state.version;
        let frame = Notice::PdfReady(published.ready.clone()).frame();
        state.latest = Some(published);
        let _ = self.events.send((0, Arc::new(frame)));
    }

    pub async fn compile(
        self: Arc<Self>,
        replies: tokio::sync::mpsc::Sender<&'static str>,
    ) -> io::Result<()> {
        if !self.policy.host_compile {
            let _ = replies.send("COMPILE_DENIED").await;
            return Ok(());
        }
        let permit = self.flight.clone().lock_owned().await;
        if replies.is_closed() {
            return Ok(());
        }
        let job = {
            let project = self.project.lock().unwrap();
            Job::capture(&project, self.sequence.load(Ordering::SeqCst))?
        };
        let needs_rc =
            !job.rc.is_empty() && self.compiles.lock().unwrap().approved.as_ref() != Some(&job.rc);
        // Retain the existing interactive policy for ordinary GUI requests.
        if (needs_rc || self.policy.stdio && !self.policy.allow_latexmkrc)
            && !self.approve(needs_rc).await?
        {
            let _ = replies.send("COMPILE_DENIED").await;
            return Ok(());
        }
        self.compiles.lock().unwrap().approved = Some(job.rc.clone());
        let main = self.project.lock().unwrap().boundary.root.join(&job.main);
        if replies.send("COMPILE_ALLOWED").await.is_err() {
            return Ok(());
        }
        let policy = self.policy;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let _lock = crate::compiler::runner::build_lock(
                &crate::compiler::runner::build_directory(&main)?,
            )?;
            let published = job.run(0, policy)?;
            self.broadcast_build(published);
            Ok::<_, io::Error>(())
        })
        .await?
    }
}

impl super::Policy {
    fn timeout(self) -> Duration {
        Duration::from_secs(self.timeout_secs.unwrap_or(60))
    }
    fn cap(self) -> u64 {
        self.max_bytes.unwrap_or(64 * 1024 * 1024)
    }
}

// One frame per select turn. Round-robin between outstanding transfer IDs.
// No bundle chunks ever occupy the CRDT broadcast queue.
#[derive(Default)]
pub struct Transfers(VecDeque<(u64, Arc<Vec<u8>>, Option<usize>)>);
impl Transfers {
    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }
    pub fn enqueue(&mut self, id: u64, bytes: Arc<Vec<u8>>) -> io::Result<()> {
        if self.0.len() >= 8 || self.0.iter().any(|t| t.0 == id) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.0.push_back((id, bytes, None));
        Ok(())
    }
    pub fn next_frame(&mut self) -> Frame {
        let (id, data, offset) = self.0.pop_front().unwrap();
        let (kind, payload, next) = match offset {
            None => (
                FrameKind::BundleMeta,
                (data.len() as u64).to_be_bytes().to_vec(),
                0,
            ),
            Some(start) => {
                let end = (start + transport::CHUNK_SIZE).min(data.len());
                (FrameKind::BundleChunk, data[start..end].to_vec(), end)
            }
        };
        if next < data.len() {
            self.0.push_back((id, data, Some(next)))
        }
        Frame {
            kind,
            payload,
            transfer_id: Some(id),
        }
    }
}

#[tokio::test]
async fn saved_host_pair_is_shared_only_through_the_local_pipe() -> io::Result<()> {
    use crate::{
        compiler::build_state::{self, Publication, Revision, Sources},
        compiler::runner,
    };
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let main = root.join("main.tex");
    let text = "ç ã é 🙂";
    fs::write(&main, text)?;
    let cache = runner::build_directory(&main)?;
    fs::create_dir_all(&cache)?;
    let output = cache.join("main.tex");
    build_state::write_test_pair(&output, "saved")?;
    let mut sources = Sources::default();
    sources.capture(&main, text);
    Publication::prepare(&output, &main, &sources, false, false)?
        .unwrap()
        .commit()?;
    let revision = Revision::open(&main).unwrap();
    let id = revision
        .dir
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for stdio in [false, true] {
        let project = Project::open(&root, &root.join(".texterm"), false, true)?;
        let host = Arc::new(Server::new(
            project,
            super::Policy {
                host_compile: true,
                stdio,
                ..Default::default()
            },
        )?);
        let result = host.clone().publish_saved(main.clone(), id.clone()).await;
        if !stdio {
            assert!(result.is_err());
            continue;
        }
        result?;
        let state = host.compiles.lock().unwrap();
        let bundle = state.latest.as_ref().unwrap();
        assert_eq!(bundle.ready.root_prefix, SAVED_ROOT);
        assert_eq!(
            *bundle.objects[&bundle.ready.pdf_hash],
            fs::read(revision.pdf())?
        );
        let mut map = String::new();
        std::io::Read::read_to_string(
            &mut flate2::read::GzDecoder::new(
                bundle.objects[&bundle.ready.synctex_hash].as_slice(),
            ),
            &mut map,
        )?;
        assert!(map.contains("Input:1:/texterm-saved/main.tex"));
    }
    drop(revision);
    runner::clean_build(&main, None)
}

#[tokio::test]
async fn changed_rc_requires_local_confirmation_even_with_host_role() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("main.tex"), "test")?;
    fs::write(root.join("texmf.cnf"), "blocked")?;
    for stdio in [false, true] {
        fs::write(root.join("latexmkrc"), "1;")?;
        let p = Project::open(root, &root.join(".texterm"), true, true)?;
        let job = Job::capture(&p, 0)?;
        assert!(!job.files.contains_key("texmf.cnf"));
        assert_eq!(job.rc.len(), 1);
        let host = Arc::new(Server::new(
            p,
            super::Policy {
                host_compile: true,
                allow_latexmkrc: true,
                stdio,
                ..Default::default()
            },
        )?);
        host.compiles.lock().unwrap().approved = Some(job.rc);
        host.save_project_file(
            root,
            &serde_json::to_string(&(root.join("latexmkrc"), "2;"))?,
        )?;
        let (tx, mut rx) = tokio::sync::mpsc::channel(2);
        let worker = tokio::spawn(host.clone().compile(tx));
        if stdio {
            tokio::time::timeout(Duration::from_secs(2), async {
                while host.compiles.lock().unwrap().local_only != Some(1) {
                    tokio::task::yield_now().await
                }
            })
            .await?;
            assert!(rx.try_recv().is_err());
            assert_eq!(host.confirm(1, false), "OK CONFIRM_COMPILE");
        }
        worker.await??;
        assert_eq!(rx.recv().await, Some("COMPILE_DENIED"));
    }
    Ok(())
}

#[test]
fn renamed_main_keeps_its_id_across_restart() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let data = root.join(".texterm");
    fs::write(
        root.join("main.tex"),
        r"\documentclass{article}\input{sec_crlf}",
    )?;
    fs::write(root.join("aaa.tex"), r"\documentclass{book}")?;
    let p = Project::open(root, &data, false, true)?;
    let id = p.meta.main_id.clone().unwrap();
    let server = Server::new(p, Default::default())?;
    server.file_op(super::tree::Command::Rename {
        file_id: id,
        relative_path: "maain.tex".into(),
        overwrite: false,
    })?;
    drop(server);
    let p = Project::open(root, &data, false, true)?;
    assert_eq!(Job::capture(&p, 0)?.main, "maain.tex");
    Ok(())
}
