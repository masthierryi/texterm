//! Background downloads have their own authenticated transport. A slow disk
//! or a large PDF cannot hold up the client's text socket.
use super::{
    Frame, FrameKind, boundary,
    bundle::{Manifest, PdfReady, hash},
    gui::{list_tree, parse_invite},
    transport::{Transport, WebSocketTransport},
};
use crate::sync::{
    build_state::{self, Sources},
    paths,
    remap::GuestRevision,
};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) struct Installed {
    pub main: PathBuf,
    pub revision: GuestRevision,
    pub sources: Sources,
    pub missing: bool,
}

struct Download {
    socket: WebSocketTransport,
    serial: u64,
    remaining: u64,
}
impl Download {
    async fn connect(link: &str) -> io::Result<Self> {
        let (addr, id, token) = parse_invite(link)?;
        Ok(Self {
            socket: WebSocketTransport::connect(addr, id, token).await?,
            serial: 1,
            remaining: boundary::SNAPSHOT_LIMIT,
        })
    }
    async fn get(&mut self, command: &str, key: &str, limit: u64) -> io::Result<Vec<u8>> {
        if self.serial > 32 {
            tokio::time::sleep(Duration::from_millis(34)).await;
        }
        self.serial += 1;
        let transfer_id = Some(self.serial);
        self.socket
            .send(Frame {
                kind: FrameKind::Control,
                transfer_id,
                payload: format!("{command} {key}").into_bytes(),
            })
            .await?;
        let mut size = None;
        let mut bytes = Vec::new();
        loop {
            let frame = self
                .socket
                .receive()
                .await?
                .ok_or(io::ErrorKind::UnexpectedEof)?;
            if frame.transfer_id != transfer_id || frame.kind == FrameKind::Awareness {
                continue;
            }
            match frame.kind {
                FrameKind::BundleMeta if size.is_none() => {
                    let len = u64::from_be_bytes(
                        frame
                            .payload
                            .try_into()
                            .map_err(|_| io::ErrorKind::InvalidData)?,
                    );
                    if len > limit || len > self.remaining {
                        return Err(io::ErrorKind::FileTooLarge.into());
                    }
                    self.remaining -= len;
                    size = Some(len);
                }
                FrameKind::BundleChunk if size.is_some() && !frame.payload.is_empty() => {
                    bytes.extend(frame.payload)
                }
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
            let len = size.unwrap();
            if bytes.len() as u64 > len {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if bytes.len() as u64 == len {
                break;
            }
        }
        if !matches!(command, "GET_BUILD" | "GET_TEXT") && hash(&bytes) != key {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(bytes)
    }
}

fn checked(root: &Path, name: &str) -> io::Result<PathBuf> {
    if !boundary::allowed(name, true) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let relative = Path::new(name);
    for part in relative
        .parent()
        .unwrap()
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let dir = paths::confined_path(root, part)?;
        if !dir.exists() {
            fs::create_dir(dir)?
        }
    }
    paths::confined_path(root, relative)
}

fn binary(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "svg" | "pdf" | "eps"
        )
    })
}

pub(super) async fn mirror(link: &str, root: &Path) -> io::Result<()> {
    let mut download = Download::connect(link).await?;
    let tree = list_tree(&mut download.socket).await?;
    let mut assets = Vec::new();
    let mut texts = String::new();
    let mut cache = HashMap::new();
    for (id, name) in tree.files {
        let path = checked(root, &name)?;
        let bytes = if let Some(digest) = tree.assets.get(&id) {
            if binary(&name) {
                assets.push((path, digest.clone()));
                continue;
            }
            download
                .get("GET_ASSET", digest, boundary::FILE_LIMIT)
                .await?
        } else {
            let bytes = download.get("GET_TEXT", &id, boundary::FILE_LIMIT).await?;
            texts.push_str(&String::from_utf8_lossy(&bytes));
            bytes
        };
        fs::write(path, bytes)?;
    }
    for (path, digest) in assets {
        // Keep unused assets discoverable. Opening one requests its contents.
        if !texts.contains(path.file_stem().unwrap().to_string_lossy().as_ref()) {
            fs::write(path, [])?;
        } else if let Some(existing) = cache.get(&digest) {
            fs::copy(existing, path)?;
        } else {
            let bytes = download
                .get("GET_ASSET", &digest, boundary::FILE_LIMIT)
                .await?;
            fs::write(&path, bytes)?;
            cache.insert(digest, path);
        }
    }
    Ok(())
}

pub(super) async fn asset(link: &str, root: &Path, name: &str, digest: &str) -> io::Result<()> {
    let bytes = Download::connect(link)
        .await?
        .get("GET_ASSET", digest, boundary::FILE_LIMIT)
        .await?;
    let path = checked(root, name)?;
    crate::config::write_file(&path, |f| f.write_all(&bytes))
}

fn rebase(
    root: &Path,
    main: &Path,
    prefix: &str,
    map: &[u8],
    missing: &mut bool,
) -> io::Result<Vec<u8>> {
    let mut raw = Vec::new();
    GzDecoder::new(map)
        .take(boundary::SNAPSHOT_LIMIT + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > boundary::SNAPSHOT_LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut out = GzEncoder::new(Vec::new(), Compression::fast());
    for line in raw.split_inclusive(|b| *b == b'\n') {
        if let Some(input) = line.strip_prefix(b"Input:") {
            let Some((tag, name)) = std::str::from_utf8(input)
                .ok()
                .and_then(|s| s.trim_end().split_once(':'))
            else {
                continue;
            };
            match paths::guest_input(root, main, prefix, name) {
                Ok(path) => writeln!(
                    out,
                    "Input:{tag}:{}",
                    path.to_string_lossy()
                        .trim_start_matches(r"\\?\")
                        .replace('\\', "/")
                )?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => *missing = true,
                Err(_) => {}
            }
        } else {
            out.write_all(line)?
        }
    }
    out.finish()
}

pub(super) async fn install(link: &str, root: &Path, ready: PdfReady) -> io::Result<Installed> {
    let mut d = Download::connect(link).await?;
    let manifest: Manifest = serde_json::from_slice(
        &d.get(
            "GET_BUILD",
            &ready.build_version.to_string(),
            boundary::FILE_LIMIT,
        )
        .await?,
    )?;
    let main = checked(root, &manifest.main)?;
    if !crate::project::tex(&main)
        || !main.is_file()
        || !manifest.sources.contains_key(&manifest.main)
    {
        return Err(io::ErrorKind::NotFound.into());
    }
    let pdf = d
        .get("GET_PDF", &ready.pdf_hash, boundary::SNAPSHOT_LIMIT)
        .await?;
    let map = d
        .get("GET_PDF", &ready.synctex_hash, boundary::SNAPSHOT_LIMIT)
        .await?;
    let mut missing = false;
    let map = rebase(root, &main, &ready.root_prefix, &map, &mut missing)?;
    d.remaining = boundary::SNAPSHOT_LIMIT;
    let mut sources = Sources::default();
    for (name, digest) in manifest.sources {
        let Ok(path) = paths::guest_input(root, &root.join("main.tex"), &ready.root_prefix, &name)
        else {
            missing = true;
            continue;
        };
        let bytes = match boundary::read(&path, 0) {
            Ok(local) if hash(&local) == digest => local,
            _ => d.get("GET_SOURCE", &digest, boundary::FILE_LIMIT).await?,
        };
        sources.capture(
            &path,
            std::str::from_utf8(&bytes).map_err(io::Error::other)?,
        );
    }
    build_state::install_guest(&main, &sources, &pdf, &map)?;
    Ok(Installed {
        main,
        sources,
        missing,
        revision: GuestRevision {
            build_version: ready.build_version,
            source_snapshot_seq: ready.source_snapshot_seq,
        },
    })
}

#[tokio::test]
#[ignore = "requires latexmk"]
async fn engine_matrix_host_publish_guest_sync_and_remap() -> io::Result<()> {
    use super::{Policy, Project, Server, auth::Role, bundle::Notice, session};
    use std::sync::Arc;
    use tokio::net::TcpListener;
    let dir = tempfile::tempdir()?;
    let host = dir.path();
    fs::create_dir(host.join("chapter"))?;
    fs::write(
        host.join("main.tex"),
        r"\documentclass{article}\begin{document}\input{chapter/test}\end{document}",
    )?;
    fs::write(host.join("chapter/test.tex"), "Hello")?;
    fs::write(host.join("photo.png"), [77u8; 320000])?;
    let data = host.join(".texterm");
    let server = Arc::new(Server::new(
        Project::open(host, &data, false, true)?,
        Policy {
            host_compile: true,
            ..Default::default()
        },
    )?);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let link = server
        .access
        .invite(listener.local_addr()?, &server.project_id, Role::Editor)?;
    tokio::spawn(async move {
        for id in 1..=u64::MAX {
            let (sock, _) = listener.accept().await.unwrap();
            tokio::spawn(session(sock, server.clone(), id));
        }
    });
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    mirror(&link, &root).await?;
    assert_eq!(fs::metadata(root.join("photo.png"))?.len(), 0);
    asset(&link, &root, "photo.png", &hash(&vec![77; 320000])).await?;
    assert_eq!(fs::metadata(root.join("photo.png"))?.len(), 320000);
    let mut d = Download::connect(&link).await?;
    d.socket
        .send(Frame {
            kind: FrameKind::Control,
            transfer_id: None,
            payload: b"REQUEST_COMPILE".to_vec(),
        })
        .await?;
    let response = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            let frame = d.socket.receive().await.unwrap().unwrap();
            if frame.payload == b"COMPILE_ALLOWED" {
                continue;
            }
            break frame;
        }
    })
    .await?;
    let Notice::PdfReady(ready) = serde_json::from_slice(&response.payload)? else {
        panic!("expected PdfReady")
    };
    assert!(data.join(format!("{}.pdf", ready.pdf_hash)).is_file());
    assert!(
        data.join(format!("{}.synctex.gz", ready.synctex_hash))
            .is_file()
    );
    let sub = root.join("chapter").join("test.tex");
    fs::write(&sub, "ç ã é 🙂\nHello")?;
    let installed = install(&link, &root, ready).await?;
    let cache = crate::compiler::runner::Cache::new(
        installed.main.clone(),
        crate::compiler::runner::BuildMode::Full,
    )?;
    let map = fs::read(cache.synctex(&installed.main).unwrap())?;
    let mut text = String::new();
    GzDecoder::new(map.as_slice()).read_to_string(&mut text)?;
    assert!(
        text.lines()
            .any(|l| l.starts_with("Input:") && l.ends_with("chapter/test.tex")),
        "{text}"
    );
    assert!(
        crate::compiler::synctex::Index::load(&installed.main, Some(&cache), Some(&root)).is_ok()
    );
    let live = ropey::Rope::from_str(&fs::read_to_string(&sub)?);
    let remap = installed.sources.get(&sub).unwrap().compare(&live);
    assert_eq!(remap.to_live(0..5).chars, 8..13);
    assert!(installed.revision.stale(0, remap.is_stale));
    Ok(())
}
