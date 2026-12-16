use super::background;
use crate::i18n::{Strings, message};
use std::{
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
    pub branch: String,
    pub remote: String,
    pub ahead: usize,
    pub count: usize,
    pub staged: Vec<File>,
    pub changes: Vec<File>,
    pub history: Vec<Commit>,
}
pub struct Commit {
    pub hash: String,
    pub age: String,
    pub subject: String,
}
#[derive(Default)]
pub struct Inspection {
    pub hash: Option<String>,
    pub files: Vec<File>,
    pub path: String,
    pub diff: String,
    pub snapshot: Option<String>,
    pub notice: Option<String>,
}
pub enum Job {
    Refresh,
    Stage(Option<File>),
    Unstage(Option<File>),
    Commit(String),
    Push,
    Pull,
    Diff(File, bool),
    History(String, Option<File>),
}

fn status(text: &str, s: &Strings) -> Repository {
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
        let mut command = Command::new("git");
        command
            .current_dir(&self.root)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .stdin(Stdio::null())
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
            if args.first() == Some(&"rev-parse") {
                return Err(self.s.git_none.clone());
            }
            // Avoid exposing credentials in remote URLs or localized output from hooks.
            let error = String::from_utf8_lossy(&output.stderr).to_lowercase();
            let s = self.s;
            let reason = if error.contains("authentication failed")
                || error.contains("permission denied (publickey)")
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
            } else if error.contains("identity unknown") || error.contains("auto-detect email") {
                &s.git_identity_error
            } else if error.contains("rejected") && args.first() == Some(&"push") {
                &s.git_push_error
            } else if error.contains("index.lock") {
                &s.git_lock_error
            } else {
                return Err(message(&s.git_action_error, "action", args[0]));
            };
            return Err(reason.clone());
        }
        String::from_utf8(output.stdout).map_err(|_| self.s.git_unreadable.clone())
    }

    fn refresh(&self) -> Result<Repository, String> {
        let mut repo = status(
            &self.run(&[
                "status",
                "--porcelain=v1",
                "-uall",
                "-z",
                "--branch",
                "--ahead-behind",
            ])?,
            self.s,
        );
        if repo.remote.is_empty() {
            repo.remote = self
                .run(&["remote"])?
                .lines()
                .next()
                .unwrap_or_default()
                .into();
        }
        if self.run(&["rev-parse", "--verify", "HEAD"]).is_ok() {
            let log = self.run(&["log", "-n", "20", "--pretty=format:%h|%ar|%s"])?;
            repo.history = log
                .lines()
                .filter_map(|row| {
                    let mut fields = row.splitn(3, '|');
                    Some(Commit {
                        hash: fields.next()?.into(),
                        age: fields.next()?.into(),
                        subject: fields.next()?.into(),
                    })
                })
                .collect();
        }
        Ok(repo)
    }

    fn change(&self, job: &Job) -> Result<(), String> {
        let mut args = match job {
            Job::Stage(_) => vec!["add", "-A", "--"],
            Job::Unstage(_) if self.run(&["rev-parse", "--verify", "HEAD"]).is_ok() => {
                vec!["reset", "-q", "HEAD", "--"]
            }
            Job::Unstage(_) => vec!["rm", "--cached", "-r", "--"],
            Job::Commit(msg) => vec!["commit", "-m", msg],
            Job::Push => vec!["push"],
            Job::Pull => vec!["pull"],
            _ => return Ok(()),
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
        Ok(())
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

enum Update {
    Repository(Repository, Option<String>, bool),
    Inspection(Inspection),
}

fn execute(root: PathBuf, job: Job, s: Strings) -> Result<Update, String> {
    let mut runner = Runner { root, s: &s };
    runner.root = PathBuf::from(
        runner
            .run(&["rev-parse", "--show-toplevel"])?
            .trim_end_matches(['\r', '\n']),
    );
    match job {
        Job::Diff(file, staged) => runner.diff(&file, staged).map(Update::Inspection),
        Job::History(hash, file) => runner.history(&hash, file.as_ref()).map(Update::Inspection),
        _ => {
            let error = runner.change(&job).err();
            let committed = matches!(job, Job::Commit(_)) && error.is_none();
            Ok(Update::Repository(runner.refresh()?, error, committed))
        }
    }
}

#[derive(Default)]
pub struct Git {
    root: Option<PathBuf>,
    pub repo: Option<Repository>,
    pub view: Inspection,
    pub snapshot: bool,
    pub message: String,
    pub error: Option<String>,
    pub refresh: bool,
    pending: Option<Receiver<Result<Update, String>>>,
    focused: bool,
}
impl Git {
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
    pub fn start(&mut self, ctx: &egui::Context, s: &Strings, job: Job) {
        if self.busy() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        self.error = None;
        let strings = s.clone();
        self.pending = Some(background(ctx, move || execute(root, job, strings)));
    }
    pub fn poll(&mut self, ctx: &egui::Context, s: &Strings, root: Option<&Path>) {
        if self.root.as_deref() != root {
            *self = Self {
                root: root.map(Path::to_owned),
                refresh: true,
                ..Self::default()
            };
        }
        let focused = ctx.input(|i| i.focused);
        self.refresh |= focused && !self.focused;
        self.focused = focused;
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(_) => Err(s.git_error.clone()),
            };
            self.pending = None;
            match result {
                Ok(Update::Repository(repo, error, committed)) => {
                    if committed {
                        self.message.clear();
                    }
                    self.repo = Some(repo);
                    self.error = error;
                    if self.view.hash.is_none() {
                        self.view = Default::default();
                    }
                }
                Ok(Update::Inspection(view)) => {
                    self.snapshot = false;
                    self.view = view;
                }
                Err(error) => {
                    if error == s.git_none || error == s.git_missing {
                        self.repo = None;
                    }
                    self.error = Some(error);
                }
            }
        }
        if std::mem::take(&mut self.refresh) {
            self.start(ctx, s, Job::Refresh);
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
            &Strings::default(),
        );
        assert_eq!(repo.ahead, 3);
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
        runner.change(&Job::Stage(Some(first.clone()))).unwrap();
        runner.change(&Job::Unstage(None)).unwrap();
        assert!(runner.refresh().unwrap().staged.is_empty());
        runner.change(&Job::Stage(None)).unwrap();
        runner.change(&Job::Commit("First | test".into())).unwrap();
        let repo = runner.refresh().unwrap();
        assert_eq!(repo.history[0].subject, "First | test");
        let view = runner.history(&repo.history[0].hash, None).unwrap();
        assert_eq!(view.snapshot.as_deref(), Some("original\n"));
        fs::write(directory.path().join("first file.tex"), "revision\n").unwrap();
        runner.change(&Job::Stage(None)).unwrap();
        let first = runner.refresh().unwrap().staged.remove(0);
        assert!(
            runner
                .diff(&first, true)
                .unwrap()
                .diff
                .contains("+revision")
        );
        runner.change(&Job::Unstage(Some(first))).unwrap();
        assert_eq!(runner.refresh().unwrap().changes.len(), 1);
    }
    use std::fs;
}
