use super::*;
use crate::collab::{boundary, tree::Command};
use std::{fs, path::Path};

fn host(root: &Path, rc: bool, initialize: bool) -> io::Result<Server> {
    let p = Project::open(root, &root.join(".texterm"), rc, initialize)?;
    Server::new(
        p,
        Policy {
            allow_latexmkrc: rc,
            ..Default::default()
        },
    )
}

fn create(name: &str) -> Command {
    Command::Create {
        relative_path: name.into(),
        overwrite: false,
    }
}

#[test]
fn move_overwrite_delete_restart_and_comments() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::create_dir(root.join("sub"))?;
    fs::write(root.join("main.tex"), "ç ã é 😀")?;
    let server = host(root, false, true)?;
    let id = {
        let mut p = server.project.lock().unwrap();
        let id = p.meta.files.keys().next().unwrap().clone();
        p.meta.comments.push(storage::Comment {
            file_id: id.clone(),
            text: "test".into(),
        });
        id
    };
    server.file_op(create("sub/new.tex"))?;
    let move_to = |overwrite| Command::Move {
        file_id: id.clone(),
        relative_path: "sub/new.tex".into(),
        overwrite,
    };
    assert!(server.file_op(move_to(false)).is_err());
    assert!(server.file_op(create("SUB/other.tex")).is_err());
    assert!(server.file_op(create("sub/NEW.TEX")).is_err());
    server.file_op(move_to(true))?;
    let seq = server.project.lock().unwrap().meta.seq;
    drop(server);
    let data = root.join(".texterm");
    let written = fs::read(data.join("session.db"))?;
    let written = String::from_utf8_lossy(&written);
    assert!(!written.contains("token") && !written.contains("texterm://"));
    let server = host(root, false, false)?;
    {
        let p = server.project.lock().unwrap();
        assert_eq!(p.meta.seq, seq);
        assert_eq!(p.meta.files[&id], Path::new("sub/new.tex"));
        assert_eq!(p.meta.comments[0].file_id, id);
        assert_eq!(p.fetch(&id)?, "ç ã é 😀".as_bytes());
    }
    server.file_op(Command::Delete { file_id: id })?;
    assert!(!root.join("sub/new.tex").exists());
    let meta = storage::Storage::open(&data)?.1;
    assert!(meta.files.is_empty() && meta.comments.is_empty());
    assert_eq!(meta.seq, seq + 1);
    Ok(())
}

#[test]
fn hosting_migrates_a_single_registered_tab_and_preserves_crlf() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let section = "ç ã é 😀\r\nsection\r\n";
    fs::write(root.join("main.tex"), "main\n")?;
    fs::write(root.join("sec_crlf.tex"), section)?;
    fs::write(root.join("figura.png"), [137, 80, 78, 71])?;
    for name in [".latexmkrc", "texmf.cnf", "decoy.aux", "decoy.log"] {
        fs::write(root.join(name), "excluded")?;
    }
    let old = host(&root, false, false)?;
    let id = old.open_text(&root, &root.join("main.tex"))?;
    drop(old);
    let data = root.join(".texterm");
    let before = storage::Storage::open(&data)?.1;
    assert!(!before.initialized && before.files.len() == 1 && before.seq == 1);
    drop(host(&root, false, true)?);
    let meta = storage::Storage::open(&data)?.1;
    assert!(meta.initialized);
    assert_eq!(meta.files[&id], Path::new("main.tex"));
    let mut names: Vec<_> = meta.files.values().map(|p| p.as_path()).collect();
    names.sort();
    assert_eq!(
        names,
        ["figura.png", "main.tex", "sec_crlf.tex"].map(Path::new)
    );
    assert_eq!(fs::read(root.join("sec_crlf.tex"))?, section.as_bytes());
    Ok(())
}

#[test]
fn migration_is_explicit_and_preserves_local_history() -> io::Result<()> {
    use crate::history::{History, Trigger};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(root.join("main.tex"), "local history")?;
    let history = History::new(root)?;
    let saved = history.snapshot(Trigger::Checkpoint, Some("before".into()), true)?;
    fs::write(root.join("main.tex"), "current")?;
    fs::create_dir(root.join("figures"))?;
    fs::write(root.join("figures/a.pdf"), "figure")?;
    fs::write(root.join("main.pdf"), "compiled")?;
    fs::write(root.join(".latexmkrc"), "private")?;
    fs::write(root.join("texmf.cnf"), "never")?;
    fs::create_dir(root.join("build"))?;
    fs::write(root.join("build/log.txt"), "private")?;
    fs::write(root.join("figures/a.tex"), "standalone")?;
    let load = |rc, init| Project::open(root, &root.join(".texterm"), rc, init);
    assert!(load(false, false)?.meta.files.is_empty());
    let p = load(false, true)?;
    assert_eq!(p.meta.files.len(), 2);
    let id = p
        .meta
        .files
        .iter()
        .find(|(_, name)| name.as_path() == Path::new("main.tex"))
        .unwrap()
        .0
        .clone();
    assert_eq!(p.fetch(&id)?, b"current");
    assert_eq!(history.snapshots()?.len(), 1);
    assert_eq!(history.contents(&saved, "main.tex")?, "local history");
    fs::remove_file(root.join("figures/a.tex"))?;
    fs::write(root.join("main.tex"), "edited while stopped")?;
    let p = load(true, false)?;
    assert_eq!(p.meta.files.len(), 3);
    assert_eq!(p.fetch(&id)?, b"edited while stopped");
    assert!(
        p.meta
            .files
            .values()
            .any(|n| n == Path::new("figures/a.pdf"))
    );
    assert!(p.meta.files.values().any(|n| n == Path::new(".latexmkrc")));
    Ok(())
}

#[test]
fn strict_portable_names_and_limits() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let s = host(root, true, false)?;
    for name in [
        "texmf.cnf",
        "TeXmF.cNf",
        "../x.tex",
        "a/../x.tex",
        r"..\x.tex",
        "/abs.tex",
        "CoN.tex",
        "PRN",
        "aux/ok.tex",
        "NUL.txt",
        "com1.tex",
        "lpt9.tex",
        "x.tex:foo.tex",
        "foo./ok.tex",
        "x.tex ",
        "x.tex.",
        ".git/a.tex",
        ".texterm/a.tex",
        "out/a.tex",
        "a.fmt",
        "a.synctex.gz.tex",
        "a.log",
        "a.aux",
        "secret.exe",
        "C:/main.tex",
        "recipes/project.cfg",
    ] {
        assert!(!boundary::allowed(name, true), "{name}");
        assert!(s.file_op(create(name)).is_err(), "{name}");
    }
    // Um PDF que nenhum documento inclui não é figura de ninguém.
    assert!(s.file_op(create("output.pdf")).is_err());
    for name in ["latexmkrc", ".latexmkrc"] {
        assert!(!boundary::allowed(name, false));
        s.file_op(create(name))?;
    }
    for ext in [
        "tex", "bib", "sty", "cls", "bst", "tikz", "pgf", "csv", "dat", "cfg", "def", "ltx", "txt",
        "md", "png", "jpg", "jpeg", "svg", "eps", "pdf",
    ] {
        assert!(boundary::allowed(&format!("figures/ç ã é 😀.{ext}"), false));
    }
    assert!(boundary::check_size(1, boundary::SNAPSHOT_LIMIT).is_err());
    fs::File::create(root.join("big.dat"))?.set_len(boundary::FILE_LIMIT + 1)?;
    assert!(matches!(host(root,true,true),Err(e) if e.kind()==io::ErrorKind::FileTooLarge));
    fs::remove_file(root.join("big.dat"))?;
    for i in 0..=boundary::SNAPSHOT_LIMIT / boundary::FILE_LIMIT {
        fs::File::create(root.join(format!("big{i}.dat")))?.set_len(boundary::FILE_LIMIT)?;
    }
    assert!(matches!(host(root,true,true),Err(e) if e.kind()==io::ErrorKind::FileTooLarge));
    Ok(())
}

#[test]
fn link_swap_blocks_fetch_and_writes() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let outside = tempfile::tempdir()?;
    let root = tmp.path();
    let sub = root.join("sub");
    fs::create_dir(&sub)?;
    fs::write(sub.join("file.tex"), "inside")?;
    fs::write(outside.path().join("file.tex"), "outside")?;
    let s = host(root, false, true)?;
    fs::rename(&sub, root.join("old"))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &sub)?;
    #[cfg(windows)]
    {
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path $env:LINK_PATH -Target $env:LINK_TARGET -ErrorAction Stop | Out-Null"])
            .env("LINK_PATH",&sub).env("LINK_TARGET",outside.path()).status()?;
        assert!(status.success());
    }
    let p = s.project.lock().unwrap();
    let id = p.meta.files.keys().next().unwrap().clone();
    assert!(p.fetch(&id).is_err());
    drop(p);
    assert!(s.file_op(create("sub/new.tex")).is_err());
    assert!(s.file_op(Command::Delete { file_id: id }).is_err());
    assert!(!outside.path().join("new.tex").exists());
    assert_eq!(
        fs::read_to_string(outside.path().join("file.tex"))?,
        "outside"
    );
    Ok(())
}

#[test]
fn failed_metadata_commit_restores_both_paths_and_sequence() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(root.join("first.tex"), "original")?;
    fs::write(root.join("second.tex"), "other")?;
    let server = host(root, false, true)?;
    let (file_id, seq) = {
        let p = server.project.lock().unwrap();
        (
            p.meta
                .files
                .iter()
                .find(|(_, n)| n.as_path() == Path::new("first.tex"))
                .unwrap()
                .0
                .clone(),
            p.meta.seq,
        )
    };
    // O Windows impede renomear a pasta com o banco aberto.
    server.project.lock().unwrap().store.fail_writes();
    assert!(
        server
            .file_op(Command::Rename {
                file_id,
                relative_path: "second.tex".into(),
                overwrite: true
            })
            .is_err()
    );
    assert_eq!(fs::read_to_string(root.join("first.tex"))?, "original");
    assert_eq!(fs::read_to_string(root.join("second.tex"))?, "other");
    assert_eq!(server.project.lock().unwrap().meta.seq, seq);
    Ok(())
}
