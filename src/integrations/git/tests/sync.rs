use super::*;

const MAIN: &str = "ç ã é 😀.tex";
const BASE: &str = "ç ã é 😀\r\nbase\r\n";

fn run(r: &Runner<'_>, args: &[&str]) -> String {
    r.run(args)
        .unwrap_or_else(|error| panic!("{args:?}: {error}"))
}

fn configure(r: &Runner<'_>) {
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.org"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        run(r, &["config", key, value]);
    }
}

struct Pair<'a> {
    _dir: tempfile::TempDir,
    local: Runner<'a>,
    peer: Runner<'a>,
    bare: Runner<'a>,
    history: History,
}

impl<'a> Pair<'a> {
    fn new(s: &'a Strings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = |name: &str| {
            let root = dir.path().join(name);
            fs::create_dir(&root).unwrap();
            Runner { root, s }
        };
        let bare = repo("bare");
        let peer = repo("peer");
        let local = repo("local");
        run(&bare, &["init", "--bare", "-b", "main"]);
        run(&peer, &["init", "-b", "main"]);
        configure(&peer);
        fs::write(peer.root.join(MAIN), BASE).unwrap();
        fs::write(peer.root.join(".gitattributes"), "*.tex text eol=crlf\n").unwrap();
        run(&peer, &["add", "."]);
        run(&peer, &["commit", "-m", "original"]);
        run(
            &bare,
            &["fetch", "--no-tags", "../peer", "HEAD:refs/heads/main"],
        );
        run(
            &local,
            &[
                "clone",
                "--config",
                "core.autocrlf=false",
                "--no-tags",
                "--origin",
                "papers",
                "../bare",
                ".",
            ],
        );
        configure(&local);
        run(&local, &["branch", "-m", "writing"]);
        assert!(run(&local, &["status", "--porcelain"]).is_empty());
        let history = History::new(&local.root).unwrap();
        Self {
            _dir: dir,
            local,
            peer,
            bare,
            history,
        }
    }
    fn incoming(&self, content: &str) {
        fs::write(self.peer.root.join(MAIN), content).unwrap();
        run(&self.peer, &["commit", "-am", "incoming"]);
        run(
            &self.bare,
            &["fetch", "--no-tags", "../peer", "HEAD:refs/heads/main"],
        );
    }
    fn change(&self, job: Job) -> Result<Option<SyncOutcome>, String> {
        self.local
            .change(&job, &self.local.root, &Access::default())
    }
    fn sync(&self) -> SyncOutcome {
        // Test the production refspec without invoking push. Only the test bare
        // repository reads the outgoing commit, via a local fast-forward fetch.
        let mut sent = false;
        let result = self
            .local
            .sync(
                &self.history,
                &self.local.working_tree().unwrap().review(),
                |args| {
                    assert_eq!(
                        args,
                        [
                            "push",
                            "--no-follow-tags",
                            "--",
                            "papers",
                            "HEAD:refs/heads/main"
                        ]
                    );
                    assert!(!self.local.state("MERGE_HEAD")?);
                    sent = true;
                    self.bare.run(&["fetch", "--no-tags", "../local", args[4]])
                },
            )
            .unwrap();
        assert_eq!(
            sent,
            matches!(
                result,
                SyncOutcome::MergedAndPushed
                    | SyncOutcome::CommittedAndPushed
                    | SyncOutcome::Pushed
            )
        );
        assert_eq!(
            run(&self.local, &["rev-parse", "HEAD"]),
            run(&self.bare, &["rev-parse", "HEAD"])
        );
        result
    }
    fn conflict(&self, content: &str) {
        fs::write(self.local.root.join(MAIN), content).unwrap();
        let remote = run(&self.bare, &["rev-parse", "HEAD"]);
        assert_eq!(
            self.local
                .sync(
                    &self.history,
                    &self.local.working_tree().unwrap().review(),
                    |_| panic!("published a conflict")
                )
                .unwrap(),
            SyncOutcome::ConflictHalted
        );
        assert_eq!(run(&self.bare, &["rev-parse", "HEAD"]), remote);
        let repo = self.local.refresh().unwrap();
        assert!(repo.merging);
        assert_eq!(repo.conflicts().next().unwrap().path, MAIN);
        assert!(
            self.local
                .compare(MAIN.into())
                .unwrap()
                .document
                .hunks
                .iter()
                .any(|h| h.right.contains("remote"))
        );
    }
}

#[test]
fn fast_forward_then_two_way_merge_preserves_crlf_and_unicode() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    let incoming = "ç ã é 😀\r\nincoming\r\n";
    pair.incoming(incoming);
    let tip = run(&pair.bare, &["rev-parse", "HEAD"]);
    assert_eq!(pair.sync(), SyncOutcome::FastForwarded);
    assert_eq!(run(&pair.local, &["rev-parse", "HEAD"]), tip);
    assert_eq!(
        fs::read_to_string(pair.local.root.join(MAIN)).unwrap(),
        incoming
    );
    fs::write(pair.local.root.join("new ç 😀.tex"), BASE).unwrap();
    pair.incoming("ç ã é 😀\r\nremote\r\n");
    assert_eq!(pair.sync(), SyncOutcome::MergedAndPushed);
    assert_eq!(
        run(&pair.local, &["log", "-1", "--format=%P"])
            .split_whitespace()
            .count(),
        2
    );
    assert_eq!(
        run(&pair.bare, &["show", "HEAD:new ç 😀.tex"]),
        BASE.replace('\r', "")
    );
    assert_eq!(
        fs::read_to_string(pair.local.root.join(MAIN)).unwrap(),
        "ç ã é 😀\r\nremote\r\n"
    );
    assert_eq!(pair.local.refresh().unwrap().count, 0);
}

#[test]
fn conflict_abort_then_choose_local_or_remote_preserves_history() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    let original = "local ç ã é 😀\r\n";
    let remote = "remote ç ã é 😀\r\n";
    pair.incoming(remote);
    pair.conflict(original);
    let head = run(&pair.local, &["rev-parse", "ORIG_HEAD"]);
    assert!(pair.local.tracking().err().unwrap().contains("MERGE_HEAD"));
    pair.change(Job::Abort).unwrap();
    assert_eq!(run(&pair.local, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        fs::read_to_string(pair.local.root.join(MAIN)).unwrap(),
        original
    );
    assert!(!pair.local.state("MERGE_HEAD").unwrap());
    for (side, expected) in [
        (Resolution::KeepLocal, original),
        (Resolution::UseRemote, remote),
    ] {
        pair.conflict(original);
        let mut plan = pair.local.compare(MAIN.into()).unwrap();
        assert_eq!(
            plan.document.line_ending,
            crate::sync::contract::LineEnding::Crlf
        );
        assert!(!plan.revision.stages[1].as_ref().unwrap().contains(&13));
        assert!(pair.local.resolve(&plan).is_err());
        plan.document.select_all(side.clone());
        pair.change(Job::Resolve(plan)).unwrap();
        assert_eq!(pair.local.refresh().unwrap().conflicts().count(), 0);
        assert_eq!(
            fs::read_to_string(pair.local.root.join(MAIN)).unwrap(),
            expected
        );
        let outcome = pair
            .change(if matches!(side, Resolution::KeepLocal) {
                Job::Abort
            } else {
                Job::Finish
            })
            .unwrap();
        assert_eq!(
            outcome,
            matches!(side, Resolution::UseRemote).then_some(SyncOutcome::MergedLocally)
        );
        assert!(!pair.local.state("MERGE_HEAD").unwrap());
    }
    let snapshots = pair.history.snapshots().unwrap();
    assert_eq!(snapshots.len(), 1);
    for saved in snapshots {
        assert!(saved.pinned);
        assert_eq!(pair.history.contents(&saved, MAIN).unwrap(), original);
    }
}

#[test]
fn reject_preflight_before_snapshot_or_stage() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    let local = &pair.local;
    fs::write(local.root.join("main.pdf"), "output").unwrap();
    let reject = |reason: &str| {
        let error = local
            .sync(&pair.history, &Review::default(), |_| {
                panic!("unexpected publish")
            })
            .unwrap_err();
        assert!(error.contains(reason), "{error}");
        assert!(local.refresh().unwrap().staged.is_empty());
        assert!(pair.history.snapshots().unwrap().is_empty());
    };
    reject("large files");
    for name in ["REBASE_HEAD", "CHERRY_PICK_HEAD"] {
        let path = local.root.join(".git").join(name);
        fs::write(&path, run(local, &["rev-parse", "HEAD"])).unwrap();
        reject(name);
        fs::remove_file(path).unwrap();
    }
    run(local, &["checkout", "--detach"]);
    reject("Detached HEAD");
    run(local, &["checkout", "writing"]);
    run(local, &["branch", "--unset-upstream"]);
    reject(&s.git_upstream_error);
    run(local, &["remote", "remove", "papers"]);
    reject("No Git remote");
}

#[test]
fn collaboration_and_pending_saves_block_mutations() {
    let s = Strings::default();
    let dir = tempfile::tempdir().unwrap();
    let local = Runner {
        root: dir.path().into(),
        s: &s,
    };
    run(&local, &["init", "-b", "main"]);
    let blocked = |access: Access, reason: &str| {
        for job in [
            Job::Sync(Review::default()),
            Job::Setup(String::new()),
            Job::Stage(None),
            Job::Unstage(None),
            Job::Commit(Review::default()),
            Job::Pull,
            Job::Push,
            Job::Abort,
            Job::Finish,
            Job::Resolve(Box::new(Comparison {
                document: DiffDocument::conflict(MAIN, String::new(), b"", [None; 3]),
                revision: Revision::default(),
            })),
        ] {
            let error = local.change(&job, dir.path(), &access).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    };
    blocked(
        Access {
            guest: true,
            ..Default::default()
        },
        "Disconnect",
    );
    let host = ProjectWriter::acquire(dir.path()).unwrap();
    blocked(Access::default(), "texterm serve");
    assert!(
        check_access(dir.path())
            .unwrap_err()
            .contains("texterm serve")
    );
    drop(host);
    assert!(check_access(dir.path()).is_ok());
    assert!(
        local
            .change(
                &Job::Sync(Review::default()),
                dir.path(),
                &Access {
                    dirty: true,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .contains("Save")
    );
    let session = isolation::workspace(dir.path()).unwrap();
    fs::create_dir_all(session).unwrap();
    let mut panel = Git::default();
    for access in [
        Access {
            hosting: true,
            ..Default::default()
        },
        Access {
            guest: true,
            ..Default::default()
        },
    ] {
        assert!(panel.sync_reason(&access).is_some());
    }
    panel.blocked = check_access(dir.path()).err();
    assert!(
        panel
            .sync_reason(&Access::default())
            .unwrap()
            .contains("Recover")
    );
    blocked(Access::default(), "Recover");
}

#[test]
fn append_rules_preserves_user_comments_endings_and_legacy_choice() {
    let dir = tempfile::tempdir().unwrap();
    let r = Runner {
        root: dir.path().into(),
        s: &Strings::default(),
    };
    run(&r, &["init", "-b", "main"]);
    let main = r.root.join(MAIN);
    let ignore = r.root.join(".gitignore");
    let attrs = r.root.join(".gitattributes");
    fs::write(&main, BASE).unwrap();
    fs::write(&ignore, "# my rules\r\n*.aux").unwrap();
    fs::write(&attrs, "# preserve\n*.bib -text\ncustom.cls text eol=lf\n").unwrap();
    let setup = || {
        r.change(
            &Job::Setup(Rules::plan(&r.root, Some(&main)).unwrap().preview()),
            &r.root,
            &Access {
                main: Some(main.clone()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let preview = Rules::plan(&r.root, Some(&main)).unwrap().preview();
    assert!(preview.contains("ç ã é 😀.pdf\r\n.texterm/"));
    assert!(preview.contains("*.md text=auto eol=crlf"));
    setup();
    let first = fs::read_to_string(&attrs).unwrap();
    assert!(first.starts_with("# preserve\n*.bib -text\n"));
    for ext in ["tex", "bib", "sty", "cls", "md"] {
        assert_eq!(
            first
                .matches(&format!("*.{ext} text=auto eol=crlf"))
                .count(),
            1
        );
    }
    assert!(first.contains("custom.cls text eol=lf"));
    let expected = "# my rules\r\n*.aux\r\nç ã é 😀.pdf\r\n.texterm/\r\n*.log\r\n*.fls\r\n*.fdb_latexmk\r\n*.synctex.gz\r\n*.toc\r\n*.out\r\n*.bbl\r\n*.bcf\r\n*.blg\r\n*.run.xml\r\n";
    assert_eq!(fs::read_to_string(&ignore).unwrap(), expected);
    assert!(!fs::read_to_string(&ignore).unwrap().contains("*.pdf"));
    fs::create_dir(r.root.join(".texterm")).unwrap();
    setup();
    setup();
    assert_eq!(fs::read_to_string(&ignore).unwrap(), expected);
    assert_eq!(fs::read_to_string(&attrs).unwrap(), first);
}

#[test]
fn origin_validation_and_blocked_sync() {
    let dir = tempfile::tempdir().unwrap();
    let r = Runner {
        root: dir.path().into(),
        s: &Strings::default(),
    };
    run(&r, &["init", "-b", "main"]);
    let mut panel = Git {
        repo: Some(r.refresh().unwrap()),
        ..Default::default()
    };
    assert!(panel.repo.as_ref().unwrap().no_remote);
    assert!(panel.request_sync(&Access::default()).is_none());
    assert!(panel.last.is_none());
    panel.last = Some(Err(panel.sync_reason(&Access::default()).unwrap().into()));
    assert!(panel.visible_result(&Access::default()).is_none());
    let add = |url: &str| r.change(&Job::AddRemote(url.into()), &r.root, &Access::default());
    for bad in ["", " ", "origin url", "-x", "remote\turl"] {
        assert_eq!(
            add(bad).unwrap_err(),
            "Enter a remote URL without whitespace or a leading dash."
        );
    }
    add("../çãé😀.git").unwrap();
    assert_eq!(
        run(&r, &["remote", "get-url", "origin"]).trim(),
        "../çãé😀.git"
    );
    assert!(!r.refresh().unwrap().no_remote);
}

#[test]
fn nested_project_cannot_auto_commit_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let runner = Runner {
        root: dir.path().into(),
        s: &Strings::default(),
    };
    run(&runner, &["init", "-b", "main"]);
    let nested = runner.root.join("nested");
    fs::create_dir(&nested).unwrap();
    fs::write(runner.root.join(MAIN), BASE).unwrap();
    let error = runner
        .change(&Job::Sync(Review::default()), &nested, &Access::default())
        .unwrap_err();
    assert!(error.contains("outside this project"), "{error}");
    assert!(runner.refresh().unwrap().staged.is_empty());
}

#[test]
fn exact_outcome_labels() {
    use SyncOutcome::*;
    for (outcome, label) in [
        (UpToDate, "Already up to date."),
        (FastForwarded, "Fast-forwarded to the upstream branch."),
        (CommittedAndPushed, "Committed and pushed local changes."),
        (Pushed, "Pushed existing local commits."),
        (MergedAndPushed, "Merged upstream changes and pushed."),
        (
            MergedLocally,
            "Merge committed locally. Sync again to push.",
        ),
        (
            ConflictHalted,
            "Merge stopped on conflicts. Nothing was pushed.",
        ),
        (
            PushRejected,
            "Push rejected. Local commits are intact. Review the upstream branch and permissions.",
        ),
    ] {
        assert_eq!(outcome.label(), label);
    }
}

#[test]
fn dirty_sync_requires_current_review_and_cancel_is_read_only() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    assert_eq!(pair.sync(), SyncOutcome::UpToDate);
    let local = &pair.local;
    fs::write(local.root.join("main.tex"), BASE).unwrap();
    fs::write(local.root.join(MAIN), "ç ã é 😀\r\n").unwrap();
    let status = run(local, &["status", "--porcelain", "-z"]);
    let head = run(local, &["rev-parse", "HEAD"]);
    let snapshots = pair.history.snapshots().unwrap();
    let access = Access::default();
    let mut panel = Git {
        repo: Some(local.refresh().unwrap()),
        ..Default::default()
    };
    assert!(panel.request_sync(&access).is_none());
    assert!(panel.sync_message.ends_with(" (2 files)"));
    assert!(panel.confirm_sync(&access, false).is_none());
    assert!(
        panel
            .last
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .contains("Sync cancelled")
    );
    assert!(panel.confirmation.is_none());
    assert_eq!(run(local, &["status", "--porcelain", "-z"]), status);
    assert_eq!(run(local, &["rev-parse", "HEAD"]), head);
    assert!(panel.request_sync(&access).is_none());
    let Some(Job::Sync(review)) = panel.confirm_sync(&access, true) else {
        panic!("confirmation missing")
    };
    fs::write(local.root.join("after.tex"), BASE).unwrap();
    assert!(
        local
            .sync(&pair.history, &review, |_| panic!())
            .unwrap_err()
            .contains("file list changed")
    );
    assert_eq!(snapshots, pair.history.snapshots().unwrap());
    assert!(local.working_tree().unwrap().staged.is_empty());
    assert_eq!(pair.sync(), SyncOutcome::CommittedAndPushed);
    let subject = run(local, &["log", "-1", "--format=%s"]);
    assert!(subject.trim().ends_with(" (3 files)"));
    assert!(!subject.contains("after.tex"));
    fs::write(local.root.join("another.tex"), BASE).unwrap();
    assert_eq!(
        local
            .sync(
                &pair.history,
                &local.working_tree().unwrap().review(),
                |_| Err(s.git_push_error.clone())
            )
            .unwrap(),
        SyncOutcome::PushRejected
    );
    assert_eq!(pair.sync(), SyncOutcome::Pushed);
}

#[test]
fn focus_refresh_replaces_detached_and_missing_upstream_state() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    let local = &pair.local;
    let mut panel = Git::default();
    let ctx = egui::Context::default();
    let poll = |panel: &mut Git, focused: bool| {
        ctx.run_ui(
            egui::RawInput {
                focused,
                ..Default::default()
            },
            |_| {
                panel.poll(
                    &ctx,
                    &s,
                    Some(&local.root),
                    Some(&local.root.join(MAIN)),
                    false,
                );
            },
        )
        .textures_delta
        .clear();
    };
    let refresh = |panel: &mut Git| {
        poll(panel, false);
        poll(panel, true);
        let start = std::time::Instant::now();
        while panel.busy() {
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(10));
            poll(panel, true);
        }
        assert!(panel.error.is_none(), "{:?}", panel.error);
        poll(panel, true);
        assert!(!panel.busy());
        panel.repo.as_ref().unwrap().preflight.clone()
    };
    run(local, &["checkout", "--detach"]);
    assert!(refresh(&mut panel).unwrap().contains("Detached HEAD"));
    run(local, &["checkout", "writing"]);
    assert_eq!(refresh(&mut panel), None);
    run(local, &["branch", "--unset-upstream"]);
    assert_eq!(refresh(&mut panel), Some(s.git_upstream_error.clone()));
    run(local, &["branch", "--set-upstream-to=papers/main"]);
    assert_eq!(refresh(&mut panel), None);
}

#[test]
fn init_only_in_a_normal_local_project() {
    let dir = tempfile::tempdir().unwrap();
    let s = Strings::default();
    let r = Runner {
        root: dir.path().to_owned(),
        s: &s,
    };
    let guest = Access {
        guest: true,
        ..Default::default()
    };
    assert!(r.change(&Job::Init, &r.root, &guest).is_err());
    assert!(!r.root.join(".git").exists());
    let copy = isolation::workspace(&r.root).unwrap();
    fs::create_dir_all(&copy).unwrap();
    let isolated = Runner { root: copy, s: &s };
    assert!(
        isolated
            .change(&Job::Init, &isolated.root, &Access::default())
            .is_err()
    );
    assert!(!isolated.root.join(".git").exists());
    let project = tempfile::tempdir().unwrap();
    let normal = Runner {
        root: project.path().into(),
        s: &s,
    };
    assert!(matches!(
        execute(
            normal.root.clone(),
            Job::Refresh,
            s.clone(),
            Access::default()
        ),
        Ok(Update::Status {
            repo: None,
            blocked: None,
            ..
        })
    ));
    normal
        .change(&Job::Init, &normal.root, &Access::default())
        .unwrap();
    assert_eq!(
        run(&normal, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "main"
    );
    assert!(
        normal
            .refresh()
            .unwrap()
            .preflight
            .unwrap()
            .contains("remote")
    );
    assert!(
        normal
            .change(&Job::Init, &normal.root, &Access::default())
            .is_err()
    );
}

#[test]
fn nested_stages_marker_fallback_and_modify_delete() {
    use crate::diff::DiffMode;
    for kind in ["diff3", "DU", "UD", "binary"] {
        let dir = tempfile::tempdir().unwrap();
        let s = Strings::default();
        let r = Runner {
            root: dir.path().to_owned(),
            s: &s,
        };
        run(&r, &["init", "-b", "main"]);
        configure(&r);
        run(&r, &["config", "merge.conflictstyle", "diff3"]);
        fs::create_dir(r.root.join("sub")).unwrap();
        let path = "sub/main.tex";
        let file = r.root.join(path);
        let commit = |content: &str| {
            let prefix = if kind == "binary" { "\0" } else { "" };
            if content.is_empty() {
                fs::remove_file(&file).unwrap();
            } else {
                fs::write(&file, format!("{prefix}{content}\n")).unwrap();
            }
            run(&r, &["add", "--", path]);
            run(&r, &["commit", "-m", "change"]);
        };
        commit("base");
        run(&r, &["checkout", "-b", "incoming"]);
        commit(if kind == "UD" { "" } else { "remote" });
        run(&r, &["checkout", "main"]);
        commit(if kind == "DU" { "" } else { "local" });
        assert!(r.run(&["merge", "incoming"]).is_err());
        let mut plan = r.compare(r"sub\main.tex".into()).unwrap();
        assert_eq!(plan.document.relative_path, path);
        if kind == "diff3" {
            assert_eq!(
                plan.revision.stages,
                [
                    Some(b"base\n".to_vec()),
                    Some(b"local\n".to_vec()),
                    Some(b"remote\n".to_vec())
                ]
            );
            let mut fallback =
                DiffDocument::conflict(path, String::new(), &fs::read(&file).unwrap(), [None; 3]);
            assert_eq!(fallback.hunks[0].base.as_deref(), Some("base\n"));
            fallback.select_all(Resolution::KeepLocal);
            assert_eq!(fallback.resolve().unwrap(), "local\n");
            let before = fs::read(&file).unwrap();
            fs::write(&file, "new external edit").unwrap();
            plan.document.select_all(Resolution::UseRemote);
            assert!(r.resolve(&plan).is_err());
            fs::write(&file, before).unwrap();
        } else if kind == "binary" {
            assert_eq!(plan.document.mode, DiffMode::BinaryOrNonUtf8);
        } else {
            assert_eq!(plan.document.mode, DiffMode::ModifyDelete);
        }
        plan.document.select_all(Resolution::UseRemote);
        r.change(&Job::Resolve(plan), &r.root, &Access::default())
            .unwrap();
        assert!(run(&r, &["ls-files", "--unmerged"]).is_empty());
        if kind == "UD" {
            assert!(!file.exists());
        } else {
            assert_eq!(
                fs::read(&file).unwrap(),
                if kind == "binary" {
                    b"\0remote\n".as_slice()
                } else {
                    b"remote\n"
                }
            );
        }
        assert_eq!(
            fs::read_dir(r.root.join("sub")).map_or(0, Iterator::count),
            usize::from(kind != "UD")
        );
    }
}

#[test]
fn fallback_without_index_and_tab_lifecycle_leave_only_the_working_file() {
    let dir = tempfile::tempdir().unwrap();
    let s = Strings::default();
    let r = Runner {
        root: dir.path().to_owned(),
        s: &s,
    };
    run(&r, &["init", "-b", "main"]);
    let file = r.root.join("main.tex");
    let contents = "<<<<<<< HEAD\r\nç ã é 🦀\r\n||||||| base\r\nnever\r\n=======\r\nremote\r\n>>>>>>> other\r\n";
    fs::write(&file, contents).unwrap();
    let mut tabs = crate::ui::diff_view::Tabs::default();
    for _ in 0..2 {
        let plan = r.compare("main.tex".into()).unwrap();
        tabs.open(
            plan.document,
            crate::ui::diff_view::Source::Git(Box::new(plan.revision)),
        );
        assert_eq!(tabs.active, Some(0));
        tabs.active = None;
    }
    assert_eq!(tabs.views.len(), 1);
    let doc = &mut tabs.views[0].document;
    doc.select_all(Resolution::KeepLocal);
    assert_eq!(doc.resolve().unwrap(), "ç ã é 🦀\r\n");
    tabs.close(0);
    assert_eq!(fs::read_to_string(file).unwrap(), contents);
    assert_eq!(fs::read_dir(&r.root).unwrap().count(), 2);
}

#[test]
fn cached_working_stats() {
    let dir = tempfile::tempdir().unwrap();
    let r = Runner {
        root: dir.path().into(),
        s: &Strings::default(),
    };
    run(&r, &["init", "-b", "main"]);
    configure(&r);
    fs::write(r.root.join(MAIN), BASE).unwrap();
    assert_eq!(r.refresh().unwrap().stats[MAIN], "untracked");
    fs::write(r.root.join("pic.png"), [0, 1]).unwrap();
    run(&r, &["add", "."]);
    let repo = r.refresh().unwrap();
    assert_eq!(repo.stats[MAIN], "new");
    assert_eq!(repo.stats["pic.png"], "binary");
    run(&r, &["commit", "-m", "base"]);
    fs::write(r.root.join(MAIN), "ç ã é 😀\r\nnew\r\nmore\r\n").unwrap();
    fs::write(r.root.join("pic.png"), [0, 2]).unwrap();
    let repo = r.refresh().unwrap();
    assert_eq!(repo.stats[MAIN], "+2 / -1");
    assert_eq!(repo.stats["pic.png"], "binary");
    assert_eq!(repo.row_stats("pic.png", false), "binary");
    run(&r, &["add", MAIN]);
    fs::write(r.root.join(MAIN), "ç ã é 😀\r\nnew\r\nmore\r\nextra\r\n").unwrap();
    fs::write(r.root.join("é.tex"), "new").unwrap();
    let repo = r.refresh().unwrap();
    assert_eq!(repo.row_stats(MAIN, true), "+2 / -1");
    assert_eq!(repo.row_stats(MAIN, false), "+1 / -0");
    assert_eq!(repo.row_stats("é.tex", false), "untracked");
    let staged = r.check_diff(&repo.staged[0], true).unwrap();
    let work = r
        .check_diff(repo.changes.iter().find(|f| f.path == MAIN).unwrap(), false)
        .unwrap();
    assert_ne!(staged.source_ref, work.source_ref);
    assert!(!staged.hunks.is_empty() && !work.hunks.is_empty());
    fs::remove_file(r.root.join(MAIN)).unwrap();
    assert_eq!(r.refresh().unwrap().row_stats(MAIN, false), "deleted");
    run(&r, &["add", "-u"]);
    assert_eq!(r.refresh().unwrap().row_stats(MAIN, true), "deleted");
}

#[test]
fn edited_commit_message() {
    let s = Strings::default();
    let pair = Pair::new(&s);
    fs::write(pair.local.root.join(MAIN), "updated").unwrap();
    let mut panel = Git {
        repo: Some(pair.local.refresh().unwrap()),
        ..Default::default()
    };
    let access = Access::default();
    for text in ["  ", "ç ã é 😀 -- custom"] {
        panel.request_sync(&access);
        let summary = panel.confirmation.as_ref().unwrap().summary();
        assert_eq!(panel.sync_message, summary);
        panel.sync_message = text.into();
        let Some(Job::Sync(review)) = panel.confirm_sync(&access, true) else {
            panic!()
        };
        if text.trim().is_empty() {
            assert_eq!(review.message, summary);
            continue;
        }
        pair.local
            .sync(&pair.history, &review, |_| Ok(String::new()))
            .unwrap();
        assert_eq!(run(&pair.local, &["log", "-1", "--format=%s"]).trim(), text);
    }
}

#[test]
fn sync_button_gates_preserve_last_action() {
    let ctx = egui::Context::default();
    let mut git = Git {
        repo: Some(Repository::default()),
        last: Some(Ok("Already up to date.")),
        ..Default::default()
    };
    ctx.run_ui(Default::default(), |ui| {
        for case in ["host", "guest", "session", "preflight", "ready"] {
            let access = Access {
                hosting: case == "host",
                guest: case == "guest",
                ..Default::default()
            };
            git.blocked = (case == "session").then(|| "Recover the isolated session.".into());
            git.repo.as_mut().unwrap().preflight =
                (case == "preflight").then(|| "Missing upstream.".into());
            for git_mode in [
                crate::config::GitMode::Simple,
                crate::config::GitMode::Advanced,
            ] {
                let config = crate::config::Config {
                    git_mode,
                    ..Default::default()
                };
                let button = crate::ui::git_modal::sync_button(ui, &config, &git, &access);
                assert_eq!(button.enabled(), case == "ready", "{case} {git_mode:?}");
            }
            if case != "ready" {
                assert!(git.request_sync(&access).is_none());
                assert_eq!(
                    git.visible_result(&access),
                    Some(&Ok("Already up to date."))
                );
            }
        }
    })
    .textures_delta
    .clear();
}
