//! O lado de quem entra em uma sessão.
//!
//! Ideia central: os arquivos descem por uma conexão própria, e um PDF grande não
//! atrasa as letras. O que chega vai para uma pasta temporária e só toma o lugar do
//! antigo depois de conferido. Entra: um convite. Sai: um espelho do projeto.
use super::{
    Frame, FrameKind, boundary,
    bundle::{Manifest, PdfReady},
    transport::{Transport, WebSocketTransport},
    tree::list_tree,
};
use crate::{
    compiler::{
        build_state::{self, Sources},
        remap::GuestRevision,
    },
    files::{paths, sha256_hex},
    tex_paths,
};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid collaboration invite")
}

pub fn parse_invite(link: &str) -> io::Result<(SocketAddr, &str, &str)> {
    let (endpoint, token) = link
        .trim()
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

pub struct Installed {
    pub main: PathBuf,
    pub revision: GuestRevision,
    pub sources: Sources,
    pub missing: Vec<String>,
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
        if !matches!(command, "GET_BUILD" | "GET_TEXT") && sha256_hex(&bytes) != key {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(bytes)
    }
}

pub fn checked(root: &Path, name: &str) -> io::Result<PathBuf> {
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

pub fn binary(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "svg" | "pdf" | "eps"
        )
    })
}

pub async fn mirror(link: &str, root: &Path) -> io::Result<super::tree::Listing> {
    let mut download = Download::connect(link).await?;
    let tree = list_tree(&mut download.socket).await?;
    let mut assets = Vec::new();
    let mut texts = String::new();
    let mut cache = HashMap::new();
    for (id, name) in &tree.files {
        let path = checked(root, name)?;
        let bytes = if let Some(digest) = tree.assets.get(id) {
            if binary(name) {
                assets.push((path, digest.clone()));
                continue;
            }
            download
                .get("GET_ASSET", digest, boundary::FILE_LIMIT)
                .await?
        } else {
            let bytes = download.get("GET_TEXT", id, boundary::FILE_LIMIT).await?;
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
    Ok(tree)
}

// Run on the session worker before notifying the UI. Only touch names from the
// previous validated listing. A move preserves the exact bytes and lazy assets.
pub async fn apply_change(
    link: &str,
    root: &Path,
    tree: &mut super::tree::Listing,
    change: &super::tree::Change,
) -> io::Result<()> {
    if change.seq <= tree.seq {
        return Ok(());
    }
    let id = &change.file_id;
    let old = tree.files.get(id).map(|n| checked(root, n)).transpose()?;
    let new = change
        .relative_path
        .as_deref()
        .map(|n| checked(root, n))
        .transpose()?;
    let replaced = change.replaced.as_ref().and_then(|k| tree.files.get(k));
    if let Some(dest) = &new {
        let overwrite = replaced == change.relative_path.as_ref();
        if !overwrite && dest.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if let Some(src) = old {
            fs::rename(src, dest)?;
        } else {
            let bytes = Download::connect(link)
                .await?
                .get("GET_TEXT", id, boundary::FILE_LIMIT)
                .await?;
            crate::files::write_file(dest, |f| f.write_all(&bytes))?;
        }
    } else if let Some(src) = old {
        fs::remove_file(src)?;
    }
    if let Some(key) = &change.replaced {
        tree.files.remove(key);
        tree.assets.remove(key);
    }
    if let Some(name) = &change.relative_path {
        tree.files.insert(id.clone(), name.clone());
    } else {
        tree.files.remove(id);
        tree.assets.remove(id);
    }
    tree.seq = change.seq;
    Ok(())
}

// A listing may have advanced during the initial download or a disconnect.
pub async fn reconcile(
    link: &str,
    root: &Path,
    previous: &mut super::tree::Listing,
    next: &super::tree::Listing,
) -> io::Result<()> {
    if previous.files != next.files {
        let mut pending = Vec::new();
        for (id, name) in &next.files {
            if previous.files.get(id) != Some(name) {
                let dest = checked(root, name)?;
                if dest.try_exists()? && !previous.files.values().any(|n| n == name) {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                pending.push((id, dest));
            }
        }
        let mut download = Download::connect(link).await?;
        let mut staged = Vec::new();
        for (id, dest) in pending {
            let bytes = download.get("GET_TEXT", id, boundary::FILE_LIMIT).await?;
            let mut tmp = tempfile::NamedTempFile::new_in(root)?;
            tmp.write_all(&bytes)?;
            staged.push((tmp, dest));
        }
        for (id, name) in &previous.files {
            if next.files.get(id) != Some(name) {
                fs::remove_file(checked(root, name)?)?;
            }
        }
        for (tmp, dest) in staged {
            tmp.persist_noclobber(dest)?;
        }
        previous.files.clone_from(&next.files);
    }
    previous.seq = next.seq;
    previous.assets.clone_from(&next.assets);
    Ok(())
}

pub async fn asset(link: &str, root: &Path, name: &str, digest: &str) -> io::Result<()> {
    // Keep a handle to the placeholder. A concurrent rename or deletion must
    // never recreate the old path after a slow asset download.
    let path = checked(root, name)?;
    let mut file = fs::OpenOptions::new().write(true).open(path)?;
    if file.metadata()?.len() != 0 {
        return Ok(());
    }
    let bytes = Download::connect(link)
        .await?
        .get("GET_ASSET", digest, boundary::FILE_LIMIT)
        .await?;
    if let Err(e) = file.write_all(&bytes) {
        file.set_len(0)?;
        return Err(e);
    }
    Ok(())
}

fn rebase(
    root: &Path,
    main: &Path,
    prefix: &str,
    map: &[u8],
    manifest: &Manifest,
    missing: &mut Vec<String>,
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
            match tex_paths::guest_input(root, main, prefix, name) {
                Ok(path) => writeln!(
                    out,
                    "Input:{tag}:{}",
                    path.to_string_lossy()
                        .trim_start_matches(r"\\?\")
                        .replace('\\', "/")
                )?,
                // SyncTeX also lists the compiler's aux files, TeX Live
                // packages and generated inputs. Only warn about sources
                // used in this build and shared in its project manifest.
                Err(e) if e.kind() == io::ErrorKind::NotFound && missing.len() < 3 => {
                    let relative = tex_paths::guest_relative(root, main, prefix, name)?;
                    let name = boundary::portable(&relative)?;
                    if crate::project::tex(&relative)
                        && boundary::allowed(&name, false)
                        && manifest.sources.contains_key(&name)
                        && !missing.contains(&name)
                    {
                        missing.push(name);
                    }
                }
                Err(_) => {}
            }
        } else {
            out.write_all(line)?
        }
    }
    out.finish()
}

pub async fn install(link: &str, root: &Path, ready: PdfReady) -> io::Result<Installed> {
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
    let mut missing = vec![];
    // checked() returned a physical path, including the Windows verbatim
    // prefix. Relative SyncTeX inputs need the same spelling for the root.
    let map = rebase(
        &root.canonicalize()?,
        &main,
        &ready.root_prefix,
        &map,
        &manifest,
        &mut missing,
    )?;
    d.remaining = boundary::SNAPSHOT_LIMIT;
    let mut sources = Sources::default();
    for (name, digest) in manifest.sources {
        // Manifest names are root-relative, including when the main document
        // is nested. Only SyncTeX records are relative to the main directory.
        let Some(path) = paths::confined_path(root, Path::new(&name))
            .ok()
            .filter(|p| boundary::allowed(&name, false) && crate::project::tex(p) && p.is_file())
        else {
            continue;
        };
        let bytes = match boundary::read(&path, 0) {
            Ok(local) if sha256_hex(&local) == digest => local,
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

#[test]
fn missing_only_lists_used_project_sources() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let main = root.join("main.tex");
    fs::write(&main, "ok")?;
    let mut raw = GzEncoder::new(Vec::new(), Compression::fast());
    let manifest = Manifest {
        main: "main.tex".into(),
        sources: [
            "main.tex",
            "renamed.tex",
            "b.tex",
            "c.tex",
            "d.tex",
            "unused.tex",
        ]
        .into_iter()
        .map(|s| (s.into(), String::new()))
        .collect(),
    };
    for (tag, name) in [
        "./main.tex",
        "c:/texlive/2026/texmf-dist/tex/latex/base/article.cls",
        "texterm-out/main.aux",
        "texterm-out/main.aux",
        "missing.sty",
        "../outside.tex",
        "generated.tex",
        "renamed.tex",
        "renamed.tex",
        "b.tex",
        "c.tex",
        "d.tex",
    ]
    .iter()
    .enumerate()
    {
        writeln!(raw, "Input:{tag}:{name}")?;
    }
    let mut missing = vec![];
    rebase(
        &root,
        &main,
        "C:/session/.texterm/.tmp",
        &raw.finish()?,
        &manifest,
        &mut missing,
    )?;
    assert_eq!(missing, ["renamed.tex", "b.tex", "c.tex"]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires latexmk"]
async fn engine_matrix_host_publish_guest_sync_and_remap() -> io::Result<()> {
    host_publish_guest_sync_and_remap(false).await?;
    host_publish_guest_sync_and_remap(true).await
}

#[cfg(test)]
async fn host_publish_guest_sync_and_remap(isolated: bool) -> io::Result<()> {
    use super::{Policy, Project, Server, auth::Role, bundle::Notice, session};
    use std::sync::Arc;
    use tokio::net::TcpListener;
    let dir = tempfile::tempdir()?;
    let host = dir.path();
    fs::create_dir(host.join("chapter"))?;
    fs::write(
        host.join("maain.tex"),
        r"\documentclass{article}\begin{document}\input{chapter/test}\end{document}",
    )?;
    fs::write(host.join("chapter/test.tex"), "Hello")?;
    fs::write(host.join("aaa.tex"), "Secondary")?;
    fs::write(host.join("photo.png"), [77u8; 320000])?;
    let original = host.canonicalize()?;
    let data = super::storage::data_dir(&original, None)?;
    let copy = if isolated {
        fs::write(host.join("maain.pdf"), b"original")?;
        super::isolation::prepare(&original, &data, false, |_| Ok(true))?
    } else {
        None
    };
    let project = Project::open_at(
        &original,
        copy.as_deref().unwrap_or(host),
        &data,
        false,
        true,
    )?;
    let server = Arc::new(Server::new(
        project,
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
    asset(&link, &root, "photo.png", &sha256_hex(&vec![77; 320000])).await?;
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
    if let Some(copy) = copy {
        let scratch = copy.canonicalize()?.to_string_lossy().replace('\\', "/");
        assert!(ready.root_prefix.starts_with(&scratch));
        let local = install(&link, &copy, ready.clone()).await?;
        assert!(local.missing.is_empty(), "{:?}", local.missing);
        assert_eq!(local.main, copy.canonicalize()?.join("maain.tex"));
        assert!(fs::read(copy.join("maain.pdf"))?.starts_with(b"%PDF"));
        assert_eq!(fs::read(host.join("maain.pdf"))?, b"original");
        super::isolation::discard(&copy)?;
    }
    fs::write(&sub, "ç ã é 🙂\nHello")?;
    let installed = install(&link, &root, ready).await?;
    assert!(installed.missing.is_empty(), "{:?}", installed.missing);
    assert_eq!(installed.main, root.join("maain.tex"));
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
