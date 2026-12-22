use super::*;
use crate::collab::{Project, storage};
use crate::compiler::build_state;

#[test]
fn optional_cloud_hint_and_preflight() -> io::Result<()> {
    for dir in ["onedrIVE", "dropbox", "GOOGLE drive", "icloud"] {
        let path = Path::new(dir).join("project");
        assert!(cloud_hint(&path, false));
        assert!(!cloud_hint(&path, true));
    }
    assert!(!cloud_hint(Path::new("my-onedrive/files"), false));
    for code in [
        r"\input{../ç ã é 😀}",
        r"\include{C:\external\a}",
        r"\input /external",
        r"\graphicspath{{assets/}{../fig/}}",
        r"\graphicspath{{/foo/}}",
    ] {
        assert!(!external_paths("main.tex", code).is_empty(), "{code}");
    }
    assert!(external_paths("sub/nested.tex", r"\input{../internal} % \include{/etc}").is_empty());
    assert_eq!(
        external_paths(
            "main.tex",
            "% ç ã é 😀\r\n\\input{sec_crlf}\r\n\\graphicspath{{fig/}{../other/}}\n\\include{/external}"
        ),
        ["main.tex:3 -> ../other/", "main.tex:4 -> /external"]
    );
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    fs::write(root.join("main.tex"), r"\input{sec_crlf}")?;
    fs::write(root.join("sec_crlf.tex"), "ç ã é 😀\r\n")?;
    fs::File::create(root.join("dummy-3-pages-300MB.pdf"))?.set_len(300_000_000)?;
    prepare(&root, &root.join(".texterm"), false, |report| {
        let text = report.summary();
        assert!(report.external.is_empty() && !report.blocked);
        assert!(text.contains(" B") && text.contains("Skipped") && text.contains("286.1 MiB"));
        assert!(!text.contains("External") && !text.contains("0.0 MiB"));
        Ok(false)
    })?;
    fs::write(
        root.join("main.tex"),
        "\\documentclass{article}\n\\input{../macros.tex}",
    )?;
    assert!(
        prepare(&root, &root.join(".texterm"), false, |report| {
            assert_eq!(report.external, ["main.tex:2 -> ../macros.tex"]);
            Ok(false)
        })?
        .is_none()
    );
    assert!(!workspace(&root)?.exists());
    fs::File::create(root.join("large.png"))?.set_len(300_000_000)?;
    assert!(
        prepare(&root, &root.join(".texterm"), false, |report| {
            assert!(report.blocked && report.summary().contains("128 MiB"));
            assert!(report.summary().contains("large.png · 286.1 MiB"));
            assert!(report.summary().contains("over 256 MiB"));
            assert_eq!(report.external, ["main.tex:2 -> ../macros.tex"]);
            Ok(true)
        })?
        .is_none()
    );
    assert!(!workspace(&root)?.exists());
    Ok(())
}

#[test]
fn isolated_identity_lock_and_pdf_publication() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let _lease = ProjectWriter::acquire(&root)?;
    let data = storage::data_dir(&root, None)?;
    fs::write(root.join("main.tex"), "ç ã é 😀\r\n")?;
    fs::write(root.join("main.pdf"), "original pdf")?;
    for name in ["texmf.cnf", "a.log", "a.fmt", ".latexmkrc", "a.synctex.gz"] {
        fs::write(root.join(name), "blocked")?;
    }
    let original = Project::open(&root, &data, false, true)?;
    let copy = prepare(&root, &data, false, |_| Ok(true))?.unwrap();
    assert_eq!(
        copy,
        crate::files::folders::local_dir()
            .join("sessions")
            .join(project_hash(&root)?)
    );
    assert_eq!(fs::read_dir(&copy)?.count(), 2);
    {
        let _lock = ProjectWriter::acquire(&copy)?;
        let project = Project::open_at(&root, &copy, &data, false, true)?;
        assert_eq!(original.id, project.id);
        assert_eq!(original.meta.files, project.meta.files);
        assert_eq!(project.boundary.root, copy.canonicalize()?);
        assert!(ProjectWriter::acquire(dir.path()).is_err());
        assert!(ProjectWriter::local(&root.join("main.tex")).is_err());
        assert!(ProjectWriter::local(&copy.join("main.tex")).is_err());
        assert!(data.join("collab_meta.json").exists());
        assert!(!root.join(".texterm").exists());
        let fixture = dir.path().join("pair.tex");
        build_state::write_test_pair(&fixture, "session")?;
        let pdf = fs::read(fixture.with_extension("pdf"))?;
        build_state::install_guest(
            &copy.join("main.tex"),
            &Default::default(),
            &pdf,
            &fs::read(fixture.with_extension("synctex.gz"))?,
        )?;
        assert_eq!(fs::read(copy.join("main.pdf"))?, pdf);
        assert_eq!(fs::read(root.join("main.pdf"))?, b"original pdf");
    }
    discard(&copy)?;
    Ok(())
}

#[test]
fn crash_recovery_snapshot_and_three_way_write_back() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let data = storage::data_dir(&root, None)?;
    let source = "ç ã é 😀\r\n";
    for name in [
        "main.tex",
        "conflict.tex",
        "missing.tex",
        "removed.tex",
        "unchanged.tex",
    ] {
        fs::write(root.join(name), source)?;
    }
    let copy = prepare(&root, &data, false, |_| Ok(true))?.unwrap();
    let manifest = load(&copy)?;
    assert_eq!(manifest.original, root);
    let base = &manifest.files["main.tex"];
    assert_eq!(base.sha256, sha256_hex(source.as_bytes()));
    assert_eq!(base.size, source.len() as u64);
    assert_eq!(base.ending, Ending::Crlf);
    fs::write(copy.join("main.tex"), "ç ã é 😀\nnew\n")?;
    fs::write(copy.join("conflict.tex"), "session")?;
    fs::write(root.join("conflict.tex"), "external")?;
    fs::remove_file(root.join("missing.tex"))?;
    fs::remove_file(copy.join("removed.tex"))?;
    fs::write(copy.join("added.tex"), "new")?;
    fs::write(root.join("added.tex"), "other")?;
    fs::create_dir(copy.join("nested"))?;
    fs::write(copy.join("nested/ç ã é 😀.tex"), "a\nb")?;
    assert!(pending()?.contains(&copy));
    assert!(prepare(&root, &data, false, |_| Ok(true)).is_err());
    let conflicts = merge(&copy, &vec![])?;
    assert_eq!(conflicts.len(), 4);
    assert_eq!(
        fs::read_to_string(root.join("main.tex"))?,
        "ç ã é 😀\r\nnew\r\n"
    );
    assert_eq!(fs::read_to_string(root.join("unchanged.tex"))?, source);
    assert_eq!(
        fs::read_to_string(root.join("nested/ç ã é 😀.tex"))?,
        "a\nb"
    );
    assert_eq!(fs::read_to_string(root.join("conflict.tex"))?, "external");
    assert_eq!(fs::read_to_string(root.join("added.tex"))?, "other");
    assert!(!root.join("missing.tex").exists());
    assert!(root.join("removed.tex").exists());
    assert!(copy.exists());
    let history = History::new(&root)?;
    let snapshots = history.snapshots()?;
    assert_eq!(history.contents(&snapshots[0], "main.tex")?, source);
    assert_eq!(snapshots[0].trigger, crate::history::Trigger::PreRestore);
    assert!(
        conflicts
            .iter()
            .find(|c| c.name == "conflict.tex")
            .unwrap()
            .comparison()
            .contains("external")
    );
    let mut choices = conflicts
        .into_iter()
        .map(|c| {
            let session = c.name == "conflict.tex";
            (
                c,
                if session {
                    Resolution::Session
                } else {
                    Resolution::Original
                },
            )
        })
        .collect::<Decisions>();
    fs::write(root.join("conflict.tex"), "changed again")?;
    let mut again = merge(&copy, &choices)?;
    assert_eq!(again.len(), 1);
    assert_eq!(
        fs::read_to_string(root.join("conflict.tex"))?,
        "changed again"
    );
    choices.push((again.pop().unwrap(), Resolution::Session));
    assert!(merge(&copy, &choices)?.is_empty());
    assert_eq!(fs::read_to_string(root.join("conflict.tex"))?, "session");
    assert!(!copy.exists());
    assert!(root.join("removed.tex").exists());
    Ok(())
}

#[test]
fn manual_resolution_is_explicit_and_preserves_eol() -> io::Result<()> {
    for end in ["\r\n", "\n"] {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let path = root.join("main.tex");
        fs::write(&path, format!("base{end}"))?;
        let copy = prepare(&root, &storage::data_dir(&root, None)?, false, |_| Ok(true))?.unwrap();
        fs::write(copy.join("main.tex"), "ç ã é\n")?;
        fs::write(&path, "external 😀\n")?;
        let conflict = merge(&copy, &vec![])?.pop().unwrap();
        let mut editor = conflict.document(&copy);
        editor.select_all(crate::diff::Resolution::KeepBoth);
        let both = editor.hunks[0].result().unwrap();
        editor.select_all(crate::diff::Resolution::Custom(format!("{both}manual\n")));
        assert_eq!(fs::read_to_string(&path)?, "external 😀\n");
        let report = merge_report(
            &copy,
            &vec![(conflict, Resolution::Edited(editor.resolve().unwrap()))],
        )?;
        assert_eq!(report.written, 1);
        assert_eq!(report.sources, [PathBuf::from("main.tex")]);
        assert!(report.conflicts.is_empty() && !copy.exists());
        assert_eq!(
            fs::read_to_string(path)?,
            format!("external 😀{end}ç ã é{end}manual{end}")
        );
    }
    Ok(())
}

#[test]
fn partial_apply_retains_external_lines_and_tracks_resolution() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    for name in ["main.tex", "more.tex"] {
        fs::write(root.join(name), "a\r\nb\r\n")?;
    }
    let copy = prepare(&root, &storage::data_dir(&root, None)?, false, |_| Ok(true))?.unwrap();
    for name in ["main.tex", "more.tex"] {
        fs::write(root.join(name), "outside\r\na\r\nlocal\r\n")?;
        fs::write(copy.join(name), "a\nç ã é 🦀\n")?;
    }
    let item = merge(&copy, &vec![])?.remove(0);
    let mut doc = item.document(&copy);
    assert_eq!(doc.mode, crate::diff::DiffMode::ThreeWayConflict);
    doc.select_all(crate::diff::Resolution::UseRemote);
    assert_eq!(
        merge(
            &copy,
            &vec![(item, Resolution::Edited(doc.resolve().unwrap()))]
        )?
        .len(),
        1
    );
    assert_eq!(
        fs::read_to_string(root.join("main.tex"))?,
        "outside\r\na\r\nç ã é 🦀\r\n"
    );
    let mut remaining = merge(&copy, &vec![])?;
    assert_eq!(remaining.len(), 1);
    assert!(
        merge(
            &copy,
            &vec![(remaining.pop().unwrap(), Resolution::Original)]
        )?
        .is_empty()
    );
    Ok(())
}
