//! Git, through the `git` program the person already has.
//!
//! The idea: to run the command the person would run, with the output made for programs
//! (`--porcelain`), instead of another implementation that disagrees with it. The work
//! leaves the screen, the state is read again after each command, and what may lose
//! something asks for confirmation and keeps a version of the project first. An error is
//! told without showing the address, which may have a password.
//!
//! In: the folder and a `Job`. Out: `Repository`, with what changed.
use super::background;
use crate::diff::{DiffDocument, Resolution};
use crate::{
    collab::isolation,
    files::writer_lock::ProjectWriter,
    history::History,
    i18n::{Strings, message},
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, TryRecvError},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub code: char,
    pub path: String,
    old: Option<String>,
}

#[derive(Default)]
pub struct Repository {
    pub root: PathBuf,
    pub merging: bool,
    pub warnings: Vec<String>,
    pub branch: String,
    pub remote: String,
    pub no_remote: bool,
    /// The address of `origin`, or of the first remote.
    pub address: String,
    pub ahead: usize,
    pub behind: usize,
    pub preflight: Option<String>,
    pub count: usize,
    pub badges: std::collections::BTreeMap<PathBuf, char>,
    pub deleted: Vec<PathBuf>,
    pub stats: std::collections::BTreeMap<String, String>,
    pub staged_stats: Stats,
    pub change_stats: Stats,
    pub staged: Vec<File>,
    pub changes: Vec<File>,
    pub history: Vec<Commit>,
}
pub struct Commit {
    pub hash: String,
    /// In seconds since 1970.
    pub when: u64,
    pub subject: String,
}
#[derive(Default)]
pub struct Inspection {
    pub hash: Option<String>,
    pub files: Vec<File>,
    pub path: String,
    pub diff: String,
    pub staged: Option<bool>,
    pub snapshot: Option<String>,
    pub notice: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    UpToDate,
    FastForwarded,
    CommittedAndPushed,
    Pushed,
    MergedAndPushed,
    MergedLocally,
    ConflictHalted,
    PushRejected,
}

impl SyncOutcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::UpToDate => "Already up to date.",
            Self::FastForwarded => "Fast-forwarded to the upstream branch.",
            Self::CommittedAndPushed => "Committed and pushed local changes.",
            Self::Pushed => "Pushed existing local commits.",
            Self::MergedAndPushed => "Merged upstream changes and pushed.",
            Self::MergedLocally => "Merge committed locally. Sync again to push.",
            Self::ConflictHalted => "Merge stopped on conflicts. Nothing was pushed.",
            Self::PushRejected => {
                "Push rejected. Local commits are intact. Review the upstream branch and permissions."
            }
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Review {
    pub commit_only: bool,
    pub paths: Vec<String>,
    pub message: String,
    pub warnings: Vec<String>,
}

#[cfg(windows)]
fn local_minute() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SYSTEMTIME);
    }
    let mut time = SYSTEMTIME::default();
    // SAFETY: GetLocalTime fills a writable SYSTEMTIME, at once.
    unsafe { GetLocalTime(&mut time) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute
    )
}

#[cfg(not(windows))]
fn local_minute() -> String {
    std::process::Command::new("date")
        .arg("+%Y-%m-%d %H:%M")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn sync_summary(minute: &str, count: usize) -> String {
    let unit = if count == 1 { "file" } else { "files" };
    format!("Git Sync: {minute} ({count} {unit})")
}

#[test]
fn sync_summary_has_only_local_minute_and_total() {
    let time = "2026-12-21 13:05";
    assert_eq!(sync_summary(time, 1), "Git Sync: 2026-12-21 13:05 (1 file)");
    assert_eq!(
        sync_summary(time, 3),
        "Git Sync: 2026-12-21 13:05 (3 files)"
    );
    let review = Review {
        paths: vec!["ç ã é 😀.tex".into()],
        ..Default::default()
    };
    assert!(
        regex::Regex::new(r"^Git Sync: \d{4}-\d{2}-\d{2} \d{2}:\d{2} \(1 file\)$")
            .unwrap()
            .is_match(&review.summary())
    );
}

impl Review {
    pub fn summary(&self) -> String {
        let Some(first) = self.paths.first() else {
            return String::new();
        };
        if !self.commit_only {
            return sync_summary(&local_minute(), self.paths.len());
        }
        let name = first.replace(['\r', '\n'], " ");
        let mut msg = format!("Update {name}");
        match self.paths.len() - 1 {
            0 => (),
            1 => msg.push_str(" (+1 file)"),
            n => msg.push_str(&format!(" (+{n} files)")),
        }
        msg
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Visit {
    Focus,
    Edge(bool),
    Reload,
}

pub enum Job {
    Refresh,
    Sync(Review),
    AddRemote(String),
    Init,
    Setup(String),
    Compare(String, Visit),
    Resolve(Box<Comparison>),
    Abort,
    Finish,
    Stage(Option<File>),
    Unstage(Option<File>),
    Commit(Review),
    Push,
    Pull,
    WorkingDiff(File),
    Diff(File, bool),
    CheckDiff(File, bool),
    History(String, Option<File>),
}

#[derive(Clone, Default, PartialEq)]
pub struct Revision {
    root: PathBuf,
    entries: String,
    work: Option<Vec<u8>>,
    stages: [Option<Vec<u8>>; 3],
}
impl Revision {
    pub fn disk(&self) -> crate::files::DiskRevision {
        crate::files::DiskRevision::new(&self.root, self.work.as_deref())
    }
}
#[derive(Clone)]
pub struct Comparison {
    pub document: DiffDocument,
    pub revision: Revision,
}

#[derive(Default)]
pub struct Access {
    pub guest: bool,
    pub hosting: bool,
    pub dirty: bool,
    pub main: Option<PathBuf>,
}

impl Access {
    pub fn blocked(&self) -> Option<&'static str> {
        if self.guest {
            Some("Disconnect from the collaboration session before changing Git files.")
        } else if self.hosting {
            Some("Stop texterm serve before changing Git files.")
        } else {
            None
        }
    }

    pub fn lease(&self, project: &Path) -> Result<ProjectWriter, String> {
        if let Some(reason) = self.blocked() {
            return Err(reason.into());
        }
        // Holds the same lock as `serve` during the whole operation, including the
        // network.
        let lease = ProjectWriter::acquire(project).map_err(|e| e.to_string())?;
        check_workspace(project)?;
        Ok(lease)
    }
}

fn check_access(project: &Path) -> Result<(), String> {
    if ProjectWriter::server_active(project).map_err(|e| e.to_string())? {
        return Err("Stop texterm serve before changing Git files.".into());
    }
    check_workspace(project)
}

fn check_workspace(project: &Path) -> Result<(), String> {
    let local = crate::files::folders::collaboration_dir().map_err(|e| e.to_string())?;
    let project = project.canonicalize().map_err(|e| e.to_string())?;
    for dir in ["sessions", "session-archive"] {
        let base = local.join(dir);
        if base.try_exists().map_err(|e| e.to_string())?
            && project.starts_with(base.canonicalize().map_err(|e| e.to_string())?)
        {
            return Err("Git changes are unavailable inside an isolated session copy.".into());
        }
    }
    if isolation::workspace(&project)
        .and_then(|p| p.try_exists())
        .map_err(|e| e.to_string())?
    {
        return Err(
            "Recover or discard the leftover collaboration session before using Git.".into(),
        );
    }
    Ok(())
}

type Stats = std::collections::BTreeMap<String, String>;
fn numstat(raw: &str) -> Stats {
    let mut rows = raw.split_terminator('\0');
    let mut stats = Stats::new();
    while let Some(row) = rows.next() {
        let mut fields = row.splitn(3, '\t');
        let (Some(a), Some(d), Some(mut path)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        // With -z, a rename has an empty third field and then the old name and the new
        // one.
        if path.is_empty() {
            let (Some(_), Some(new)) = (rows.next(), rows.next()) else {
                break;
            };
            path = new;
        }
        stats.insert(
            path.into(),
            if a == "-" || d == "-" {
                "binary".into()
            } else {
                format!("+{a} / -{d}")
            },
        );
    }
    stats
}
fn file_stats(files: &[File], mut stats: Stats) -> Stats {
    files
        .iter()
        .map(|file| {
            let diff = stats.remove(&file.path);
            let label = match file.code {
                '?' => "untracked".into(),
                'D' => "deleted".into(),
                'A' if diff.as_deref() != Some("binary") => "new".into(),
                'U' => "Conflict".into(),
                _ => diff.unwrap_or_else(|| "+0 / -0".into()),
            };
            (file.path.clone(), label)
        })
        .collect()
}
impl Repository {
    pub fn row_stats(&self, path: &str, staged: bool) -> &str {
        let cache = if staged {
            &self.staged_stats
        } else {
            &self.change_stats
        };
        cache
            .get(path)
            .or_else(|| self.stats.get(path))
            .map_or("+0 / -0", String::as_str)
    }

    fn staged_review(&self) -> Review {
        let paths: Vec<_> = self.staged.iter().map(|f| f.path.clone()).collect();
        let warnings = self
            .warnings
            .iter()
            .filter(|path| paths.contains(path))
            .cloned()
            .collect();
        Review {
            commit_only: true,
            paths,
            warnings,
            ..Default::default()
        }
    }

    pub fn review(&self) -> Review {
        let mut paths: Vec<_> = self
            .staged
            .iter()
            .chain(&self.changes)
            .flat_map(|file| std::iter::once(&file.path).chain(&file.old))
            .cloned()
            .collect();
        paths.sort();
        paths.dedup();
        Review {
            commit_only: false,
            paths,
            message: String::new(),
            warnings: self.warnings.clone(),
        }
    }

    pub fn conflicts(&self) -> impl Iterator<Item = &File> {
        self.changes.iter().filter(|f| f.code == 'U')
    }
}

fn status(text: &str, root: &Path, s: &Strings) -> Repository {
    let mut repo = Repository::default();
    let mut records = text.split('\0');
    while let Some(row) = records.next() {
        if let Some(header) = row.strip_prefix("## ") {
            let header = header
                .strip_prefix("No commits yet on ")
                .or_else(|| header.strip_prefix("Initial commit on "))
                .unwrap_or(header);
            let (branch, upstream) = header.split_once("...").unwrap_or((header, ""));
            repo.branch = if branch.starts_with("HEAD ") {
                s.git_detached.clone()
            } else {
                branch.into()
            };
            repo.remote = upstream
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .into();
            repo.behind = upstream
                .split_once("behind ")
                .and_then(|(_, v)| v.split([',', ']']).next()?.parse().ok())
                .unwrap_or(0);
            repo.ahead = upstream
                .split_once("ahead ")
                .and_then(|(_, v)| v.split([',', ']']).next()?.parse().ok())
                .unwrap_or(0);
            continue;
        }
        let Some(path) = row.get(3..) else { continue };
        let [x, y] = [row.as_bytes()[0] as char, row.as_bytes()[1] as char];
        if x == '!' {
            continue;
        }
        repo.count += 1;
        let old = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            records.next().map(str::to_owned)
        } else {
            None
        };
        let conflict = x == 'U' || y == 'U' || matches!((x, y), ('A', 'A') | ('D', 'D'));
        let code = if conflict {
            'U'
        } else if y != ' ' {
            y
        } else {
            x
        };
        let full = root.join(path);
        for parent in full
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(root))
        {
            let marker = repo.badges.entry(parent.to_owned()).or_insert('•');
            if conflict {
                *marker = 'U';
            }
        }
        repo.badges.insert(full, code);
        if x != ' ' && x != '?' && !conflict {
            repo.staged.push(File {
                code: x,
                path: path.into(),
                old: old.clone(),
            });
        }
        if y != ' ' || conflict {
            repo.changes.push(File {
                code: if conflict { 'U' } else { y },
                path: path.into(),
                old: if x == ' ' { old } else { None },
            });
        }
    }
    repo.deleted = repo
        .badges
        .iter()
        .filter(|(_, code)| **code == 'D')
        .map(|(path, _)| path.clone())
        .collect();
    repo
}

fn commit_files(text: &str) -> Vec<File> {
    let mut records = text.split('\0');
    let mut files = vec![];
    while let Some(code) = records.next().and_then(|v| v.chars().next()) {
        let old = if matches!(code, 'R' | 'C') {
            records.next().map(str::to_owned)
        } else {
            None
        };
        let Some(path) = records.next() else { break };
        files.push(File {
            code,
            path: path.into(),
            old,
        });
    }
    files
}

struct Runner<'a> {
    root: PathBuf,
    s: &'a Strings,
}
impl Runner<'_> {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        String::from_utf8(self.bytes(args)?).map_err(|_| self.s.git_unreadable.clone())
    }
    fn bytes(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        #[cfg(any(test, feature = "testing"))]
        assert_ne!(args[0], "push", "tests must use the local publish callback");
        if matches!(args[0], "fetch" | "pull" | "push") {
            crate::network::allow(args[0])?;
        }
        let mut command = Command::new("git");
        command
            .current_dir(&self.root)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            // Without a name in its settings, Git would sign with the user of the computer.
            .args(["-c", "user.useConfigOnly=true"])
            .args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let output = command.output().map_err(|_| self.s.git_missing.clone())?;
        if !output.status.success()
            && !(args.contains(&"--no-index") && output.status.code() == Some(1))
        {
            // Avoids showing credentials of remote addresses or the translated output of
            // hooks.
            let error = String::from_utf8_lossy(&output.stderr).to_lowercase();
            if args.first() == Some(&"rev-parse") && error.contains("not a git repository") {
                return Err(self.s.git_none.clone());
            }
            let s = self.s;
            let reason = if error.contains("authentication failed")
                || error.contains("permission denied (publickey)")
                || error.contains("terminal prompts disabled")
                || error.contains("could not read username")
                || error.contains("authentication canceled")
            {
                &s.git_auth_error
            } else if error.contains("no upstream") || error.contains("no tracking information") {
                &s.git_upstream_error
            } else if error.contains("unable to access")
                || error.contains("could not read from remote")
                || error.contains("no configured push destination")
            {
                &s.git_remote_error
            } else if error.contains("unmerged")
                || error.contains("conflict")
                || error.contains("would be overwritten")
            {
                &s.git_conflict_error
            } else if error.contains("identity unknown") || error.contains("auto-detect") {
                &s.git_identity_error
            } else if args[0] == "push"
                && (error.contains("rejected")
                    || error.contains("non-fast-forward")
                    || error.contains("fetch first"))
            {
                &s.git_push_error
            } else if error.contains("index.lock") {
                &s.git_lock_error
            } else {
                return Err(message(&s.git_action_error, "action", args[0]));
            };
            return Err(reason.clone());
        }
        Ok(output.stdout)
    }

    fn state(&self, name: &str) -> Result<bool, String> {
        let path = self.run(&["rev-parse", "--git-path", name])?;
        self.root
            .join(path.trim_end())
            .try_exists()
            .map_err(|e| e.to_string())
    }

    fn working_tree(&self) -> Result<Repository, String> {
        let mut repo = status(
            &self.run(&[
                "status",
                "--porcelain=v1",
                "-uall",
                "-z",
                "--branch",
                "--ahead-behind",
            ])?,
            &self.root,
            self.s,
        );
        repo.root = self.root.clone();
        repo.merging = self.state("MERGE_HEAD")?;
        for file in repo
            .staged
            .iter()
            .chain(&repo.changes)
            .filter(|f| f.code != 'D')
        {
            let path = self.root.join(&file.path);
            if crate::project::build_file(&path)
                || file.path.to_ascii_lowercase().ends_with(".pdf")
                || path
                    .symlink_metadata()
                    .is_ok_and(|m| m.len() >= 10 * 1024 * 1024)
            {
                repo.warnings.push(file.path.clone());
            }
        }
        repo.warnings.sort();
        repo.warnings.dedup();
        Ok(repo)
    }

    fn refresh(&self) -> Result<Repository, String> {
        let mut repo = self.working_tree()?;
        let remotes = self.run(&["remote"])?;
        let first = remotes.lines().find(|name| *name == "origin");
        if let Some(name) = first.or(remotes.lines().next()) {
            let address = self.run(&["remote", "get-url", name]);
            repo.address = address.unwrap_or_default().trim().into();
        }
        repo.no_remote = remotes.trim().is_empty();
        repo.preflight = self.tracking().err();
        if repo.preflight.is_none() && repo.conflicts().next().is_some() {
            repo.preflight = Some(self.s.git_conflict_error.clone());
        }
        let head = self.run(&["rev-parse", "--verify", "HEAD"]).is_ok();
        if repo.count > 0 {
            let read = |base: Option<&str>| -> Result<Stats, String> {
                let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--numstat", "-z"];
                args.extend(base);
                args.push("--");
                Ok(numstat(&self.run(&args)?))
            };
            if !repo.staged.is_empty() {
                repo.staged_stats = file_stats(&repo.staged, read(Some("--cached"))?);
            }
            if !repo.changes.is_empty() {
                repo.change_stats = file_stats(&repo.changes, read(None)?);
            }
            repo.stats = if repo.changes.is_empty() || !head {
                repo.staged_stats.clone()
            } else if repo.staged.is_empty() {
                repo.change_stats.clone()
            } else {
                read(Some("HEAD"))?
            };
            let mut rows = std::collections::BTreeMap::new();
            for file in repo.staged.iter().chain(&repo.changes) {
                let label = match file.code {
                    '?' => "untracked".into(),
                    'D' => "deleted".into(),
                    'A' if !repo.stats.get(&file.path).is_some_and(|s| s == "binary") => {
                        "new".into()
                    }
                    'U' => self
                        .compare(file.path.clone())
                        .map_or_else(|_| "Conflict".into(), |v| v.document.conflict_stats()),
                    _ => repo
                        .stats
                        .get(&file.path)
                        .cloned()
                        .unwrap_or_else(|| "+0 / -0".into()),
                };
                rows.insert(file.path.clone(), label);
            }
            repo.stats = rows;
        }
        if head {
            let log = self.run(&["log", "-n", "20", "--pretty=format:%h|%ct|%s"])?;
            repo.history = log
                .lines()
                .filter_map(|row| {
                    let mut fields = row.splitn(3, '|');
                    Some(Commit {
                        hash: fields.next()?.into(),
                        when: fields.next()?.parse().ok()?,
                        subject: fields.next()?.into(),
                    })
                })
                .collect();
        }
        Ok(repo)
    }

    fn change(
        &self,
        job: &Job,
        project: &Path,
        access: &Access,
    ) -> Result<Option<SyncOutcome>, String> {
        let _lease = access.lease(project)?;
        let project_dir = project.canonicalize().map_err(|e| e.to_string())?;
        let repo_dir = self.root.canonicalize().map_err(|e| e.to_string())?;
        if project_dir != repo_dir {
            // The lock of the project already covers the servers of the folders above.
            // Also checks the session of the working tree.
            check_workspace(&self.root)?;
            // A commit takes the whole index. The work of a neighbor project is not
            // published along.
            if matches!(job, Job::Sync(_)) {
                let prefix = project_dir
                    .strip_prefix(&repo_dir)
                    .map_err(|_| self.s.git_none.clone())?;
                let repo = self.working_tree()?;
                if repo
                    .staged
                    .iter()
                    .chain(&repo.changes)
                    .flat_map(|f| std::iter::once(&f.path).chain(&f.old))
                    .any(|path| !Path::new(path).starts_with(prefix))
                {
                    return Err("There are changes outside this project. Open the repository root to review them before syncing.".into());
                }
            }
        }
        if access.dirty
            && matches!(
                job,
                Job::Sync(_)
                    | Job::Resolve(..)
                    | Job::Abort
                    | Job::Finish
                    | Job::Pull
                    | Job::Setup(_)
            )
        {
            return Err("Save all edited buffers and wait for saves to finish, then retry.".into());
        }
        if matches!(job, Job::Resolve(..) | Job::Abort | Job::Finish)
            && !self.state("MERGE_HEAD")?
        {
            return Err("There is no merge in progress. Refresh Git status.".into());
        }
        let mut args = match job {
            Job::Sync(approved) => {
                let history = History::new(project).map_err(|e| e.to_string())?;
                return self
                    .sync(&history, approved, |args| self.run(args))
                    .map(Some);
            }
            Job::AddRemote(url) => {
                if url.is_empty()
                    || url.starts_with('-')
                    || url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
                {
                    return Err("Enter a remote URL without whitespace or a leading dash.".into());
                }
                vec!["remote", "add", "origin", url]
            }
            Job::Init => {
                if self.root != project || !self.uninitialized()? {
                    return Err("Open a local project without a Git repository first.".into());
                }
                vec!["init", "-b", "main"]
            }
            Job::Setup(preview) => {
                let plan = Rules::plan(project, access.main.as_deref())?;
                if plan.preview() != *preview {
                    return Err("Rules changed. Check the refreshed preview and retry.".into());
                }
                plan.append()?;
                return Ok(None);
            }
            Job::Resolve(plan) => return self.resolve(plan).map(|_| None),
            Job::Abort => vec!["merge", "--abort"],
            Job::Finish => vec!["commit", "--no-edit"],
            Job::Stage(_) => vec!["add", "-A", "--"],
            Job::Unstage(_) if self.run(&["rev-parse", "--verify", "HEAD"]).is_ok() => {
                vec!["reset", "-q", "HEAD", "--"]
            }
            Job::Unstage(_) => vec!["rm", "--cached", "-r", "--"],
            Job::Commit(review) => {
                let current = self.working_tree()?;
                let staged = current.staged_review();
                if current.merging
                    || staged.paths.is_empty()
                    || staged.paths != review.paths
                    || staged.warnings != review.warnings
                {
                    return Err("Staged files changed. Review them again before committing.".into());
                }
                vec!["commit", "-m", &review.message]
            }
            Job::Push => vec!["push"],
            Job::Pull => vec!["pull", "--no-rebase", "--no-autostash"],
            _ => return Ok(None),
        };
        match job {
            Job::Stage(Some(file)) | Job::Unstage(Some(file)) => {
                args.push(&file.path);
                if file.code == 'R'
                    && let Some(old) = &file.old
                {
                    args.push(old);
                }
            }
            Job::Stage(None) | Job::Unstage(None) => args.push("."),
            _ => {}
        }
        self.run(&args)?;
        Ok(matches!(job, Job::Finish).then_some(SyncOutcome::MergedLocally))
    }

    fn uninitialized(&self) -> Result<bool, String> {
        if self
            .root
            .join(".git")
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            return Ok(false);
        }
        match self.run(&["rev-parse", "--git-dir"]) {
            Ok(_) => Ok(false),
            Err(e) if e == self.s.git_none => Ok(true),
            Err(e) => Err(e),
        }
    }

    fn tracking(&self) -> Result<Tracking, String> {
        let git_dir = self.run(&["rev-parse", "--absolute-git-dir"])?;
        for marker in [
            "MERGE_HEAD",
            "REBASE_HEAD",
            "rebase-merge",
            "rebase-apply",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "sequencer",
        ] {
            if Path::new(git_dir.trim_end())
                .join(marker)
                .try_exists()
                .map_err(|e| e.to_string())?
            {
                return Err(format!(
                    "Finish or abort the existing Git operation ({marker}) before syncing."
                ));
            }
        }
        let head = self
            .run(&["symbolic-ref", "--quiet", "HEAD"])
            .map_err(|_| "Detached HEAD. Switch to a local branch before syncing.")?;
        let remotes = self.run(&["remote"])?;
        if remotes.trim().is_empty() {
            return Err("No Git remote configured. Add a remote and set the branch upstream before syncing.".into());
        }
        let refs = self.run(&[
            "for-each-ref",
            "--format=%(refname)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(upstream)",
            head.trim_end(),
        ])?;
        let missing = || self.s.git_upstream_error.clone();
        let row = refs
            .lines()
            .find(|row| row.split('\0').next() == Some(head.trim_end()))
            .ok_or_else(missing)?;
        let mut fields = row.split('\0').skip(1);
        let remote = fields.next().ok_or_else(missing)?;
        let branch = fields.next().ok_or_else(missing)?;
        let upstream = fields.next().ok_or_else(missing)?;
        if remote.is_empty() || !branch.starts_with("refs/heads/") || upstream.is_empty() {
            return Err(missing());
        }
        if !remotes.lines().any(|name| name == remote) || remote.starts_with('-') || remote == "." {
            return Err("Configure the upstream to track a branch on an existing remote.".into());
        }
        if self.run(&["remote", "get-url", remote])?.trim().is_empty() {
            return Err(self.s.git_remote_error.clone());
        }
        self.run(&["rev-parse", "--verify", "@{upstream}^{commit}"])
            .map_err(
                |_| "Upstream branch not found. Fetch it or fix the branch tracking configuration.",
            )?;
        Ok(Tracking {
            remote: remote.into(),
            branch: branch.into(),
            upstream: upstream.into(),
        })
    }

    fn sync(
        &self,
        history: &History,
        approved: &Review,
        publish: impl FnOnce(&[&str]) -> Result<String, String>,
    ) -> Result<SyncOutcome, String> {
        let tracking = self.tracking()?;
        let repo = self.working_tree()?;
        if repo.conflicts().next().is_some() {
            return Err(self.s.git_conflict_error.clone());
        }
        if repo.staged.iter().chain(&repo.changes).any(|f| {
            f.code != 'D'
                && f.path
                    .split('/')
                    .any(|part| part.eq_ignore_ascii_case(".texterm"))
        }) {
            return Err("Exclude legacy .texterm/ metadata before syncing. Use the project rules or review tracked files in Advanced mode.".into());
        }
        if repo.warnings != approved.warnings {
            return Err("Review generated or large files before syncing.".into());
        }
        if repo.review().paths != approved.paths {
            return Err("The file list changed. Review the changes and confirm again.".into());
        }
        let mut committed = false;
        history
            .before_git_sync()
            .map_err(|e| format!("Cannot save the Git Sync recovery checkpoint: {e}"))?;
        // Only stages paths of the state that was reviewed, never what appeared during
        // the copy.
        for files in repo.changes.chunks(32) {
            let mut args = vec!["add", "-A", "--"];
            args.extend(files.iter().map(|f| f.path.as_str()));
            self.run(&args)?;
        }
        if repo.count != 0 {
            let staged = self.working_tree()?;
            if !staged.changes.is_empty()
                || staged
                    .review()
                    .paths
                    .iter()
                    .any(|path| !approved.paths.contains(path))
                || staged
                    .warnings
                    .iter()
                    .any(|path| !approved.warnings.contains(path))
            {
                return Err(
                    "Files changed during staging. Review the working tree and retry Git Sync."
                        .into(),
                );
            }
            if !staged.staged.is_empty() {
                let message = if approved.message.trim().is_empty() {
                    approved.summary()
                } else {
                    approved.message.clone()
                };
                self.run(&["commit", "-m", &message])?;
                committed = true;
            }
        }
        self.run(&[
            "fetch",
            "--no-tags",
            "--",
            &tracking.remote,
            &tracking.branch,
        ])?;
        // Only merges the branch it just fetched, never an old reference to it.
        let fetched = self.run(&["rev-parse", "--verify", "FETCH_HEAD"])?;
        if fetched != self.run(&["rev-parse", "--verify", &tracking.upstream])? {
            return Err(
                "Fetch did not update the tracking branch. Check the remote fetch refspec.".into(),
            );
        }
        let before = self.run(&["rev-parse", "--verify", "HEAD"])?;
        if before == fetched {
            return Ok(SyncOutcome::UpToDate);
        }
        let merge = self.run(&[
            "merge",
            "--no-edit",
            "--ff",
            "--no-autostash",
            "--no-squash",
            fetched.trim(),
        ]);
        if !self.run(&["ls-files", "-u", "-z"])?.is_empty() {
            return Ok(SyncOutcome::ConflictHalted);
        }
        merge?;
        if self.state("MERGE_HEAD")? {
            return Err("Finish the merge before pushing.".into());
        }
        let after = self.run(&["rev-parse", "--verify", "HEAD"])?;
        if after == fetched {
            return Ok(SyncOutcome::FastForwarded);
        }
        match publish(&[
            "push",
            "--no-follow-tags",
            "--",
            &tracking.remote,
            &format!("HEAD:{}", tracking.branch),
        ]) {
            Err(reason) if reason == self.s.git_push_error => Ok(SyncOutcome::PushRejected),
            Err(reason) => Err(reason),
            Ok(_) if before != after => Ok(SyncOutcome::MergedAndPushed),
            Ok(_) if committed => Ok(SyncOutcome::CommittedAndPushed),
            Ok(_) => Ok(SyncOutcome::Pushed),
        }
    }

    fn revision(&self, path: &str) -> Result<Revision, String> {
        let file = crate::files::paths::confined_path(&self.root, Path::new(path))
            .map_err(|e| e.to_string())?;
        let work = match fs::read(file) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let entries = self.run(&["ls-files", "--unmerged", "-z", "--", path])?;
        let mut stages = [None, None, None];
        let mut listed = [false; 3];
        let mut unavailable = None;
        for record in entries.split_terminator('\0') {
            let (header, name) = record.split_once('\t').ok_or("Invalid index entry")?;
            if name != path || !header.starts_with("100") {
                return Err("Expected a regular unmerged file.".into());
            }
            let stage = match header.split_whitespace().last() {
                Some("1") => 1,
                Some("2") => 2,
                Some("3") => 3,
                _ => return Err("Invalid index stage".into()),
            };
            listed[stage - 1] = true;
            match self.bytes(&["show", &format!(":{stage}:{path}")]) {
                Ok(bytes) => stages[stage - 1] = Some(bytes),
                Err(e) => unavailable = Some(e),
            }
        }
        if let Some(e) = unavailable {
            // A failed read never proves a deletion. Only falls back to the working file
            // when it has conflict marks of its own.
            if !listed[1]
                || !listed[2]
                || !work.as_deref().is_some_and(|b| {
                    crate::diff::textual(b)
                        && crate::diff::has_markers(std::str::from_utf8(b).unwrap())
                })
                || stages.iter().flatten().any(|b| !crate::diff::textual(b))
            {
                return Err(e);
            }
            stages = [None, None, None];
        }
        Ok(Revision {
            root: self.root.clone(),
            entries,
            work,
            stages,
        })
    }

    fn compare(&self, path: String) -> Result<Box<Comparison>, String> {
        let path = path.replace('\\', "/");
        let revision = self.revision(&path)?;
        let mut document = DiffDocument::conflict(
            &path,
            format!("git:{}", self.root.display()),
            revision.work.as_deref().unwrap_or_default(),
            revision.stages.each_ref().map(|v| v.as_deref()),
        );
        if revision.entries.is_empty() && document.hunks.is_empty() {
            return Err("This file no longer has a conflict. Refresh Git status.".into());
        }
        if revision.stages.iter().all(Option::is_none) {
            document.notice = Some("Index stages unavailable. Showing working-tree markers.");
        }
        Ok(Box::new(Comparison { document, revision }))
    }

    fn resolve(&self, plan: &Comparison) -> Result<(), String> {
        let doc = &plan.document;
        let path = &doc.relative_path;
        if self.revision(path)? != plan.revision {
            return Err(
                "The working file or index changed. Close and reopen the comparison.".into(),
            );
        }
        let file = crate::files::paths::confined_path(&self.root, Path::new(path))
            .map_err(|e| e.to_string())?;
        let result = if doc.non_textual_reason.is_some() {
            let index = match doc.whole {
                Resolution::KeepLocal => 1,
                Resolution::UseRemote => 2,
                _ => return Err("Choose a file resolution first.".into()),
            };
            plan.revision.stages[index].as_deref().map(|bytes| {
                if crate::diff::textual(bytes) {
                    doc.line_ending
                        .render(std::str::from_utf8(bytes).unwrap())
                        .into_owned()
                        .into_bytes()
                } else {
                    bytes.to_owned()
                }
            })
        } else {
            Some(doc.resolve()?.into_bytes())
        };
        let temp = if let Some(bytes) = result {
            if crate::diff::textual(&bytes)
                && crate::diff::has_markers(std::str::from_utf8(&bytes).unwrap())
            {
                return Err("Cannot stage unresolved conflict markers.".into());
            }
            Some(
                crate::files::stage_file(&file, |f| {
                    if let Ok(meta) = file.metadata() {
                        f.set_permissions(meta.permissions())?;
                    }
                    f.write_all(&bytes)
                })
                .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let expected = plan.revision.work.as_deref().map(crate::files::sha256_hex);
        crate::files::publish_checked(&file, temp, expected.as_deref())
            .map_err(|e| e.to_string())?;
        self.run(&["add", "-A", "--", path])?;
        Ok(())
    }

    fn check_diff(&self, file: &File, staged: bool) -> Result<Box<DiffDocument>, String> {
        let path = &file.path;
        let old = file.old.as_ref().unwrap_or(path);
        let before = if matches!(file.code, '?' | 'A') {
            Vec::new()
        } else {
            let spec = if staged {
                format!("HEAD:{old}")
            } else {
                format!(":{old}")
            };
            self.bytes(&["cat-file", "blob", &spec])?
        };
        let after = if file.code == 'D' {
            Vec::new()
        } else if staged {
            self.bytes(&["cat-file", "blob", &format!(":{path}")])?
        } else {
            let target = crate::files::paths::confined_path(&self.root, Path::new(path))
                .map_err(|e| e.to_string())?;
            fs::read(target).map_err(|e| e.to_string())?
        };
        let mut doc = DiffDocument::history(
            path,
            format!("git-inspect:{staged}:{}", self.root.display()),
            &before,
            &after,
        );
        doc.left_label = if staged { "HEAD" } else { "Index" };
        doc.right_label = if staged { "Index" } else { "Working tree" }.into();
        doc.notice = match file.code {
            '?' => Some("Untracked file"),
            'D' => Some("Deleted file"),
            'A' => Some("New file"),
            _ => None,
        };
        Ok(Box::new(doc))
    }
    fn diff(&self, file: &File, staged: bool) -> Result<Inspection, String> {
        let mut args = vec!["diff", "--no-ext-diff", "--no-color"];
        if staged {
            args.push("--cached");
        }
        if file.code == '?' {
            args.extend(["--no-index", "--", "/dev/null"]);
        } else {
            args.push("--");
        }
        args.push(&file.path);
        if let Some(old) = &file.old {
            args.push(old);
        }
        Ok(Inspection {
            path: file.path.clone(),
            diff: self.run(&args)?,
            staged: Some(staged),
            ..Default::default()
        })
    }

    fn history(&self, hash: &str, file: Option<&File>) -> Result<Inspection, String> {
        let files = commit_files(&self.run(&["show", "--name-status", "--pretty=", "-z", hash])?);
        let mut view = Inspection {
            hash: Some(hash.into()),
            files,
            ..Default::default()
        };
        if let Some(file) = file.or_else(|| view.files.first()) {
            view.path = file.path.clone();
            let mut args = vec![
                "show",
                "--no-ext-diff",
                "--no-color",
                "--pretty=",
                hash,
                "--",
                &file.path,
            ];
            if let Some(old) = &file.old {
                args.push(old);
            }
            view.diff = self.run(&args)?;
            if file.code == 'D' {
                view.notice = Some(self.s.git_deleted.clone());
            } else {
                match self.run(&["show", &format!("{hash}:{}", file.path)]) {
                    Ok(text) if !text.contains('\0') => view.snapshot = Some(text),
                    _ => view.notice = Some(self.s.git_unreadable.clone()),
                }
            }
        }
        Ok(view)
    }
}

struct Rules {
    files: Vec<(PathBuf, String)>,
}

impl Rules {
    fn plan(project: &Path, main: Option<&Path>) -> Result<Self, String> {
        let root = project.canonicalize().map_err(|e| e.to_string())?;
        let main = main
            .and_then(|p| p.canonicalize().ok())
            .filter(|p| p.starts_with(&root) && crate::project::compiles(p))
            .ok_or("Choose the main document of the project first.")?;
        let pdf = main.with_extension("pdf");
        let name = pdf
            .strip_prefix(&root)
            .ok()
            .and_then(Path::to_str)
            .ok_or("Invalid PDF name")?;
        if name.contains(['\r', '\n']) {
            return Err("Invalid PDF name".into());
        }
        let mut literal = String::new();
        for ch in name.chars() {
            if ch == std::path::MAIN_SEPARATOR {
                literal.push('/');
            } else {
                if matches!(ch, '#' | '!' | '[' | ']' | '?' | '*' | '\\') {
                    literal.push('\\');
                }
                literal.push(ch);
            }
        }
        let source = fs::read(&main).map_err(|e| e.to_string())?;
        let eol = if source.windows(2).any(|w| w == b"\r\n") {
            "crlf"
        } else {
            "lf"
        };
        let attrs = ["tex", "typ", "md", "bib", "sty", "cls"]
            .map(|ext| format!("*.{ext} text=auto eol={eol}"));
        let mut files = Vec::new();
        for (file, entries) in [
            (
                ".gitignore",
                [literal, ".texterm/".into()]
                    .into_iter()
                    .chain(
                        [
                            "*.aux",
                            "*.log",
                            "*.fls",
                            "*.fdb_latexmk",
                            "*.synctex.gz",
                            "*.toc",
                            "*.out",
                            "*.bbl",
                            "*.bcf",
                            "*.blg",
                            "*.run.xml",
                        ]
                        .map(String::from),
                    )
                    .collect::<Vec<_>>(),
            ),
            (".gitattributes", attrs.to_vec()),
        ] {
            let path = crate::files::paths::confined_path(&root, Path::new(file))
                .map_err(|e| e.to_string())?;
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(format!("Cannot read {file}: {e}")),
            };
            let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let mut extra = String::new();
            for entry in entries {
                if text.lines().any(|line| line == entry) {
                    continue;
                }
                if extra.is_empty() && !text.is_empty() && !text.ends_with('\n') {
                    extra.push_str(newline);
                }
                extra.push_str(&entry);
                extra.push_str(newline);
            }
            if !extra.is_empty() {
                files.push((path, extra));
            }
        }
        Ok(Self { files })
    }

    fn preview(&self) -> String {
        if self.files.is_empty() {
            return "All rules are already present.".into();
        }
        self.files
            .iter()
            .map(|(path, lines)| {
                format!(
                    "{}\n{}",
                    path.file_name().unwrap().to_string_lossy(),
                    lines.trim_matches(['\r', '\n'])
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn append(self) -> Result<(), String> {
        for (path, extra) in self.files {
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut file| file.write_all(extra.as_bytes()))
                .map_err(|e| format!("Cannot append to {}: {e}", path.display()))?;
        }
        Ok(())
    }
}

struct Tracking {
    remote: String,
    branch: String,
    upstream: String,
}

enum Update {
    Status {
        repo: Option<Box<Repository>>,
        blocked: Option<String>,
        rules: Result<String, String>,
    },
    Completed(Option<&'static str>, bool),
    Inspection(Inspection),
    Checked(Box<DiffDocument>, bool),
    Comparison(Box<Comparison>, Visit),
    Resolved(Option<String>),
}

pub fn is_worktree(root: &Path, s: &Strings) -> bool {
    Runner {
        root: root.to_owned(),
        s,
    }
    .run(&["rev-parse", "--show-toplevel"])
    .is_ok()
}

fn execute(root: PathBuf, job: Job, s: Strings, access: Access) -> Result<Update, String> {
    let mut runner = Runner {
        root: root.clone(),
        s: &s,
    };
    if !matches!(job, Job::Init) {
        match runner.run(&["rev-parse", "--show-toplevel"]) {
            Ok(path) => runner.root = PathBuf::from(path.trim_end_matches(['\r', '\n'])),
            Err(e)
                if matches!(job, Job::Refresh) && e == s.git_none && runner.uninitialized()? =>
            {
                return Ok(Update::Status {
                    repo: None,
                    blocked: check_access(&root).err(),
                    rules: Err(e),
                });
            }
            Err(e) => return Err(e),
        }
    }
    match job {
        Job::Refresh => {
            let blocked = check_access(&root)
                .and_then(|_| {
                    if root == runner.root {
                        Ok(())
                    } else {
                        check_workspace(&runner.root)
                    }
                })
                .err();
            Ok(Update::Status {
                repo: Some(Box::new(runner.refresh()?)),
                blocked,
                rules: Rules::plan(&root, access.main.as_deref()).map(|plan| plan.preview()),
            })
        }
        Job::Compare(path, visit) => runner
            .compare(path)
            .map(|view| Update::Comparison(view, visit)),
        Job::WorkingDiff(file) => {
            if file.code == '?' || runner.run(&["rev-parse", "--verify", "HEAD"]).is_err() {
                return runner.diff(&file, file.code != '?').map(Update::Inspection);
            }
            let mut args = vec![
                "diff",
                "--no-ext-diff",
                "--no-color",
                "HEAD",
                "--",
                &file.path,
            ];
            if let Some(old) = &file.old {
                args.push(old);
            }
            Ok(Update::Inspection(Inspection {
                diff: runner.run(&args)?,
                path: file.path,
                ..Default::default()
            }))
        }
        Job::CheckDiff(file, staged) => runner
            .check_diff(&file, staged)
            .map(|doc| Update::Checked(doc, staged)),
        Job::Diff(file, staged) => runner.diff(&file, staged).map(Update::Inspection),
        Job::History(hash, file) => runner.history(&hash, file.as_ref()).map(Update::Inspection),
        _ => {
            let outcome = runner.change(&job, &root, &access)?;
            match &job {
                Job::Resolve(plan) => {
                    return Ok(Update::Resolved(Some(plan.document.relative_path.clone())));
                }
                Job::Abort => return Ok(Update::Resolved(None)),
                _ => {}
            }
            let notice = match job {
                Job::Commit(_) => Some("Committed staged changes locally."),
                Job::AddRemote(_) => Some("Added origin."),
                Job::Setup(_) => Some("Project rules checked. Review the files before committing."),
                Job::Init => Some("Initialized main."),
                _ => outcome.map(SyncOutcome::label),
            };
            let synced = matches!(
                outcome,
                Some(
                    SyncOutcome::UpToDate
                        | SyncOutcome::FastForwarded
                        | SyncOutcome::CommittedAndPushed
                        | SyncOutcome::Pushed
                        | SyncOutcome::MergedAndPushed
                )
            );
            Ok(Update::Completed(notice, synced))
        }
    }
}

#[derive(Default)]
pub struct Git {
    root: Option<PathBuf>,
    pub repo: Option<Repository>,
    pub view: Inspection,
    pub checked: Option<(Box<DiffDocument>, bool)>,
    pub comparison: Option<(Box<Comparison>, Visit)>,
    pub resolved: Option<Option<String>>,
    pub snapshot: bool,
    pub error: Option<String>,
    pub refresh: bool,
    pub last: Option<Result<&'static str, String>>,
    pub writing: bool,
    pub reload: bool,
    pub uninitialized: bool,
    pub rules: Option<Result<String, String>>,
    pub blocked: Option<String>,
    pub sync_requested: bool,
    pub remote_url: String,
    pub people: super::forge::People,
    pub synced: bool,
    session_review: bool,
    pub session_files: Vec<String>,
    pub status_updated: bool,
    pub confirmation: Option<Review>,
    pub sync_message: String,
    pub confirmation_after_session: bool,
    pub approved: bool,
    pending: Option<Receiver<Result<Update, String>>>,
    refreshing: bool,
    focused: bool,
    collaborating: bool,
}
impl Git {
    pub fn blocked(&self, access: &Access) -> Option<&str> {
        access.blocked().or(self.blocked.as_deref())
    }
    pub fn sync_reason(&self, access: &Access) -> Option<&str> {
        self.reason(access, false)
    }
    pub fn commit_only(&self) -> bool {
        self.confirmation.as_ref().is_some_and(|r| r.commit_only)
    }
    pub fn request_commit(&mut self, access: &Access) {
        if self.busy() || self.refresh || self.blocked(access).is_some() {
            return;
        }
        let Some(repo) = &self.repo else { return };
        if repo.staged.is_empty() || repo.merging || repo.conflicts().next().is_some() {
            return;
        }
        let review = repo.staged_review();
        self.confirmation_after_session = false;
        self.sync_message = review.summary();
        self.confirmation = Some(review);
        self.approved = false;
    }
    pub fn review_reason(&self, access: &Access) -> Option<&str> {
        if self.commit_only() {
            return self
                .blocked(access)
                .or_else(|| (self.busy() || self.refresh).then_some("Wait for Git to finish."));
        }
        self.reason(
            access,
            self.confirmation_after_session && !self.session_files.is_empty(),
        )
    }
    fn reason(&self, access: &Access, saving_on_confirm: bool) -> Option<&str> {
        self.blocked(access)
            .or_else(|| {
                (access.dirty && !saving_on_confirm)
                    .then_some("Save all edited buffers and wait for saves to finish.")
            })
            .or_else(|| self.repo.as_ref()?.preflight.as_deref())
            .or_else(|| (self.busy() || self.refresh).then_some("Wait for Git to finish."))
            .or_else(|| {
                self.repo
                    .is_none()
                    .then_some("No Git repository available.")
            })
    }
    pub fn open_session_sync(&mut self, root: &Path) {
        if self.root.as_deref() != Some(root) {
            *self = Self {
                root: Some(root.to_owned()),
                ..Default::default()
            };
        }
        self.open(true);
        self.session_review = true;
    }
    pub fn session_ready(&self) -> bool {
        self.session_review && !self.busy() && !self.refresh
    }

    /// Waits for the state after the closing; never decides by a kept one.
    pub fn show_session_review(&mut self, files: Vec<String>) -> bool {
        if self
            .repo
            .as_ref()
            .is_some_and(|r| r.count == 0 && r.ahead == 0 && r.behind == 0)
        {
            self.last = Some(Ok("Up to date"));
            self.session_review = false;
            self.sync_requested = false;
            self.synced = true;
            return false;
        }
        self.session_files = files;
        true
    }

    fn review(&self) -> Option<Review> {
        if self.commit_only() {
            let repo = self.repo.as_ref()?;
            return (!repo.merging && repo.conflicts().next().is_none())
                .then(|| repo.staged_review());
        }
        let mut review = self.repo.as_ref()?.review();
        if self.confirmation_after_session {
            review.paths.extend_from_slice(&self.session_files);
            review.paths.sort();
            review.paths.dedup();
        }
        Some(review)
    }

    pub fn open(&mut self, sync: bool) {
        self.session_review = false;
        self.confirmation_after_session = false;
        self.session_files.clear();
        self.synced = false;
        self.refresh = true;
        self.sync_requested = sync;
        self.confirmation = None;
    }
    pub fn request_sync(&mut self, access: &Access) -> Option<Job> {
        self.sync_requested = false;
        self.synced = false;
        let review_session = std::mem::take(&mut self.session_review);
        self.confirmation_after_session = review_session;
        if self.review_reason(access).is_some() {
            return None;
        }
        let review = self.review()?;
        if review.paths.is_empty() && !review_session {
            return Some(Job::Sync(review));
        }
        self.sync_message = review.summary();
        self.confirmation = Some(review);
        self.approved = false;
        None
    }
    pub fn close_panel(&mut self) {
        self.confirmation_after_session = false;
        self.session_files.clear();
        if self.confirmation.is_some() || self.sync_requested {
            self.last = Some(Ok(if self.commit_only() {
                "Commit cancelled."
            } else {
                "Sync cancelled (changes not committed)"
            }));
            self.confirmation = None;
            self.sync_requested = false;
            self.session_review = false;
        }
    }
    pub fn confirm_sync(&mut self, access: &Access, accept: bool) -> Option<Job> {
        if !accept {
            self.last = Some(Ok(if self.commit_only() {
                "Commit cancelled."
            } else {
                "Sync cancelled (changes not committed)"
            }));
            self.confirmation = None;
            self.confirmation_after_session = false;
            self.session_files.clear();
            return None;
        }
        if self.busy()
            || self.refresh
            || self.review_reason(access).is_some()
            || (!self.confirmation.as_ref()?.warnings.is_empty() && !self.approved)
        {
            return None;
        }
        let mut review = self.confirmation.take()?;
        review.message = if self.sync_message.trim().is_empty() {
            review.summary()
        } else {
            self.sync_message.trim().to_owned()
        };
        Some(if review.commit_only {
            Job::Commit(review)
        } else {
            Job::Sync(review)
        })
    }
    pub fn visible_result(&self, access: &Access) -> Option<&Result<&'static str, String>> {
        self.last.as_ref().filter(|result| {
            let Err(error) = result else { return true };
            ![
                self.blocked(access),
                self.error.as_deref(),
                self.repo.as_ref().and_then(|r| r.preflight.as_deref()),
                self.sync_reason(access),
            ]
            .contains(&Some(error.as_str()))
        })
    }
    pub fn check_restore(&self, access: &Access) -> Result<(), String> {
        access
            .lease(self.root.as_deref().ok_or("Open a project first.")?)
            .map(drop)
    }
    pub fn blocks_build(&self) -> bool {
        self.writing
            || self
                .repo
                .as_ref()
                .is_some_and(|repo| repo.conflicts().next().is_some())
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn badge(&self, s: &Strings) -> Option<String> {
        let repo = self.repo.as_ref()?;
        Some(
            message(&s.git_badge, "n", &repo.count.to_string())
                .replace("{ahead}", &repo.ahead.to_string())
                .replace("{branch}", &repo.branch),
        )
    }
    pub fn start(&mut self, ctx: &egui::Context, s: &Strings, job: Job, access: Access) {
        if self.busy() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        self.refreshing = matches!(job, Job::Refresh);
        self.writing = !matches!(
            job,
            Job::Refresh
                | Job::WorkingDiff(_)
                | Job::CheckDiff(..)
                | Job::Diff(..)
                | Job::History(..)
                | Job::Compare(..)
        );
        if self.writing {
            self.confirmation = None;
        }
        let strings = s.clone();
        self.pending = Some(background(ctx, move || execute(root, job, strings, access)));
    }
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        s: &Strings,
        root: Option<&Path>,
        main: Option<&Path>,
        collaborating: bool,
    ) {
        if self.root.as_deref() != root {
            *self = Self {
                root: root.map(Path::to_owned),
                refresh: true,
                ..Self::default()
            };
        }
        let focused = ctx.input(|i| i.focused);
        self.refresh |= (focused && !self.focused) || self.collaborating != collaborating;
        self.collaborating = collaborating;
        self.focused = focused;
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(_) => Err(s.git_error.clone()),
            };
            self.pending = None;
            self.status_updated |= self.refreshing;
            self.reload = std::mem::take(&mut self.writing);
            self.refresh |= !self.refreshing;
            if self.reload && self.view.hash.is_none() {
                self.view = Default::default();
            }
            match result {
                Ok(Update::Status {
                    repo,
                    blocked,
                    rules,
                }) => {
                    self.uninitialized = repo.is_none();
                    self.repo = repo.map(|r| *r);
                    self.blocked = blocked;
                    self.rules = Some(rules);
                    if self.repo.as_ref().is_some_and(|r| !r.no_remote) {
                        self.remote_url.clear();
                    }
                    self.error = None;
                    if self.confirmation.is_some() && self.confirmation != self.review() {
                        self.last = Some(Ok(if self.commit_only() {
                            "Commit cancelled because staged files changed."
                        } else {
                            "Sync cancelled because the file list changed."
                        }));
                        self.confirmation = None;
                    }
                }
                Ok(Update::Completed(notice, synced)) => {
                    self.synced = synced;
                    self.last = notice.map(Ok);
                }
                Ok(Update::Comparison(view, visit)) => self.comparison = Some((view, visit)),
                Ok(Update::Resolved(path)) => {
                    if let Some(repo) = &mut self.repo {
                        repo.changes.retain(|f| {
                            f.code != 'U' || path.as_ref().is_some_and(|p| p != &f.path)
                        });
                        if path.is_none() {
                            repo.merging = false;
                        }
                    }
                    self.last = Some(Ok(if path.is_some() {
                        "Resolution staged."
                    } else {
                        "Merge aborted. Local commits and recovery checkpoints are intact."
                    }));
                    self.resolved = Some(path);
                }
                Ok(Update::Checked(doc, staged)) => self.checked = Some((doc, staged)),
                Ok(Update::Inspection(view)) => {
                    self.snapshot = false;
                    self.view = view;
                }
                Err(error) if self.refreshing => {
                    self.repo = None;
                    self.uninitialized = false;
                    if self.confirmation.is_some() {
                        self.last = Some(Ok(if self.commit_only() {
                            "Commit cancelled because refresh failed."
                        } else {
                            "Sync cancelled because refresh failed."
                        }));
                    }
                    self.confirmation = None;
                    self.error = Some(error);
                }
                Err(error) => self.last = Some(Err(error)),
            }
        }
        if std::mem::take(&mut self.refresh) {
            self.start(
                ctx,
                s,
                Job::Refresh,
                Access {
                    main: main.map(Path::to_owned),
                    ..Default::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn porcelain_splits_index_and_worktree() {
        let repo = status(
            "## main...origin/main [ahead 3, behind 2]\0MM a b.tex\0?? c\0R  new\0old\0 D gone\0UU conflict\0",
            Path::new("repo"),
            &Strings::default(),
        );
        assert_eq!(repo.ahead, 3);
        assert_eq!(repo.behind, 2);
        assert_eq!(repo.count, 5);
        assert_eq!(repo.staged.len(), 2);
        assert_eq!(repo.changes.len(), 4);
        assert_eq!(repo.staged[0].path, "a b.tex");
        assert_eq!(repo.staged[1].old.as_deref(), Some("old"));
        assert_eq!(repo.changes[1].code, '?');
        assert_eq!(
            commit_files("R100\0old\0new\0M\0a b.tex\0")[1].path,
            "a b.tex"
        );
    }
    #[test]
    fn tree_status_groups_unicode_paths_and_conflicts() {
        let root = Path::new("repo");
        let repo = status(
            "## No commits yet on main\0 M a/b/ç ã é 😀.tex\0?? a/b/new file\0 D a/gone\0AA a/conflict\0A  added\0",
            root,
            &Strings::default(),
        );
        assert_eq!(repo.badges.len(), 8);
        for (path, code) in [
            ("a/b/ç ã é 😀.tex", 'M'),
            ("a/b/new file", '?'),
            ("a/gone", 'D'),
            ("a/conflict", 'U'),
            ("added", 'A'),
            ("a/b", '•'),
            ("a", 'U'),
            ("", 'U'),
        ] {
            assert_eq!(repo.badges[&root.join(path)], code);
        }
        assert_eq!(repo.deleted, [root.join("a/gone")]);
    }
    #[test]
    fn local_confirmation_commits_only_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let runner = Runner {
            root: dir.path().into(),
            s: &Strings::default(),
        };
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "Tester"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
        ] {
            runner.run(args).unwrap();
        }
        fs::write(dir.path().join("main.tex"), "index").unwrap();
        runner.run(&["add", "--", "main.tex"]).unwrap();
        fs::write(dir.path().join("main.tex"), "unstaged").unwrap();
        fs::write(dir.path().join("other.tex"), "untracked").unwrap();
        let access = Access::default();
        let mut git = Git {
            repo: Some(runner.refresh().unwrap()),
            ..Default::default()
        };
        git.request_commit(&access);
        assert_eq!(git.sync_message, "Update main.tex");
        git.sync_message = "  \t ".into();
        let job = git.confirm_sync(&access, true).unwrap();
        assert!(matches!(job, Job::Commit(_)));
        runner.change(&job, dir.path(), &access).unwrap();
        assert_eq!(runner.run(&["show", "HEAD:main.tex"]).unwrap(), "index");
        let repo = runner.refresh().unwrap();
        assert_eq!(repo.history[0].subject, "Update main.tex");
        assert_eq!(repo.changes.len(), 2);
        assert!(!dir.path().join(".git/FETCH_HEAD").exists());
    }
    #[test]
    fn repository_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let runner = Runner {
            root: directory.path().into(),
            s: &Strings::default(),
        };
        runner.run(&["init", "-q"]).unwrap();
        runner.run(&["config", "user.name", "Tester"]).unwrap();
        runner
            .run(&["config", "user.email", "test@example.com"])
            .unwrap();
        runner.run(&["config", "commit.gpgsign", "false"]).unwrap();
        fs::write(directory.path().join("first file.tex"), "original\n").unwrap();
        let first = runner.refresh().unwrap().changes.remove(0);
        assert!(
            runner
                .diff(&first, false)
                .unwrap()
                .diff
                .contains("+original")
        );
        let change = |job| {
            runner
                .change(&job, directory.path(), &Access::default())
                .unwrap()
        };
        change(Job::Stage(Some(first.clone())));
        change(Job::Unstage(None));
        assert!(runner.refresh().unwrap().staged.is_empty());
        change(Job::Stage(None));
        let mut review = runner.refresh().unwrap().staged_review();
        review.message = "First | test".into();
        change(Job::Commit(review));
        let repo = runner.refresh().unwrap();
        assert_eq!(repo.history[0].subject, "First | test");
        let view = runner.history(&repo.history[0].hash, None).unwrap();
        assert_eq!(view.snapshot.as_deref(), Some("original\n"));
        fs::write(directory.path().join("first file.tex"), "revision\n").unwrap();
        change(Job::Stage(None));
        let first = runner.refresh().unwrap().staged.remove(0);
        assert!(
            runner
                .diff(&first, true)
                .unwrap()
                .diff
                .contains("+revision")
        );
        change(Job::Unstage(Some(first)));
        assert_eq!(runner.refresh().unwrap().changes.len(), 1);
    }
    mod sync;
}
