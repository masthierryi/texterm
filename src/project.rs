use crate::config::{Config, SplitSizes, config_dir, write_data_file};
use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Workspace {
    show_project_tree: bool,
    problems_panel_height: f32,
    project_tree_width: f32,
    hide_build_files: bool,
    show_status_bar: bool,
    show_problems_panel: bool,
    inline_preview: bool,
    word_wrap: bool,
    line_numbers: bool,
    relative_line_numbers: bool,
    image_default_dir: String,
    image_placement: String,
    image_default_width: String,
    image_include_caption: bool,
    image_include_label: bool,
    snippets_enabled: bool,
    main_tex: Option<PathBuf>,
    manual_main_tex: Option<PathBuf>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self::capture(&Config::default(), None)
    }
}
impl Workspace {
    fn capture(c: &Config, main_tex: Option<PathBuf>) -> Self {
        Self {
            show_project_tree: c.show_project_tree,
            problems_panel_height: c.problems_panel_height,
            project_tree_width: c.project_tree_width,
            hide_build_files: c.hide_build_files,
            show_status_bar: c.show_status_bar,
            show_problems_panel: c.show_problems_panel,
            inline_preview: c.inline_preview,
            word_wrap: c.word_wrap,
            line_numbers: c.line_numbers,
            relative_line_numbers: c.relative_line_numbers,
            image_default_dir: c.image_default_dir.clone(),
            image_placement: c.image_placement.clone(),
            image_default_width: c.image_default_width.clone(),
            image_include_caption: c.image_include_caption,
            image_include_label: c.image_include_label,
            snippets_enabled: c.snippets_enabled,
            main_tex,
            manual_main_tex: None,
        }
    }
    fn apply(&self, c: &mut Config) {
        c.show_project_tree = self.show_project_tree;
        c.problems_panel_height = self.problems_panel_height.clamp(90., 450.);
        c.project_tree_width = self.project_tree_width;
        c.hide_build_files = self.hide_build_files;
        c.show_status_bar = self.show_status_bar;
        c.show_problems_panel = self.show_problems_panel;
        c.inline_preview = self.inline_preview;
        c.word_wrap = self.word_wrap;
        c.line_numbers = self.line_numbers;
        c.relative_line_numbers = self.relative_line_numbers;
        c.image_default_dir = self.image_default_dir.clone();
        c.image_placement = self.image_placement.clone();
        c.image_default_width = self.image_default_width.clone();
        c.image_include_caption = self.image_include_caption;
        c.image_include_label = self.image_include_label;
        c.snippets_enabled = self.snippets_enabled;
        c.project_tree_width = c.project_tree_width.clamp(160., 560.);
    }
}
type States = BTreeMap<String, Workspace>;
fn states(path: &Path) -> io::Result<States> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(States::new()),
        Err(e) => Err(e),
    }
}
#[derive(Default)]
pub struct Project {
    pub(crate) splits: SplitSizes,
    pub project_root: Option<PathBuf>,
    pub main_tex: Option<PathBuf>,
    pub manual_main_tex: Option<PathBuf>,
    pub revision: u64,
    pub entries: Vec<PathBuf>,
    pub dirs: HashSet<PathBuf>,
    key: String,
    baseline: Option<Workspace>,
    last: Option<Workspace>,
    watch: Option<notify::RecommendedWatcher>,
    rescan_at: Option<std::time::Instant>,
    changes: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    changed_sources: HashSet<PathBuf>,
}
pub fn tex(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tex"))
}

pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if result.file_name().is_some() => {
                result.pop();
            }
            _ => result.push(part),
        }
    }
    result
}
fn source(path: &Path) -> String {
    strip_comments(&fs::read_to_string(path).unwrap_or_default())
}
pub(crate) fn strip_comments(text: &str) -> String {
    let mut code = String::new();
    for line in text.lines() {
        let mut escaped = false;
        for ch in line.chars() {
            if ch == '%' && !escaped {
                break;
            }
            escaped = ch == '\\' && !escaped;
            code.push(ch);
        }
        code.push('\n');
    }
    code
}
pub(crate) fn standalone(text: &str) -> bool {
    static CLASS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"\\documentclass\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}").unwrap()
    });
    CLASS
        .captures(text)
        .is_some_and(|c| c[1].trim() != "subfiles")
}
pub fn resolve_main_tex(
    active_tex: &Path,
    project_root: Option<&Path>,
    manual_main_tex: Option<&Path>,
) -> PathBuf {
    resolve_source(
        active_tex,
        project_root,
        manual_main_tex,
        fs::read_to_string(active_tex).ok().as_deref(),
    )
}
pub fn resolve_source(
    active_tex: &Path,
    project_root: Option<&Path>,
    manual_main_tex: Option<&Path>,
    source_text: Option<&str>,
) -> PathBuf {
    static ROOT: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?i)^%\s*!\s*tex\s+root\s*=\s*(.+?)\s*$").unwrap()
    });
    static INCLUDE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"\\(?:input|include)\b\s*(?:\{([^}]+)\}|([^\s{}]+))").unwrap()
    });
    let Some(parent) = active_tex.parent() else {
        return active_tex.to_owned();
    };
    let pinned = manual_main_tex.filter(|p| tex(p) && p.is_file());
    if let Some(text) = source_text {
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if !line.is_empty() && !line.starts_with('%') {
                break;
            }
            if let Some(c) = ROOT.captures(line) {
                return normalize(&parent.join(c[1].trim_matches(['"', '\''])));
            }
        }
        if standalone(&strip_comments(text)) {
            return pinned
                .filter(|p| p.parent() == Some(parent))
                .unwrap_or(active_tex)
                .to_owned();
        }
    }
    let active = normalize(active_tex);
    for dir in parent.ancestors() {
        if project_root.is_some_and(|root| !dir.starts_with(root)) {
            break;
        }
        if let Some(pin) = pinned.filter(|p| p.parent() == Some(dir)) {
            return pin.to_owned();
        }
        let mut candidates = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !tex(&path)
                    || path == active_tex
                    || !entry.file_type().is_ok_and(|ty| ty.is_file())
                {
                    continue;
                }
                let code = source(&path);
                if !standalone(&code) {
                    continue;
                }
                let includes = INCLUDE.captures_iter(&code).any(|cap| {
                    let name = cap
                        .get(1)
                        .or_else(|| cap.get(2))
                        .unwrap()
                        .as_str()
                        .trim()
                        .trim_matches('"');
                    let mut target = normalize(&dir.join(name));
                    if !tex(&target) {
                        target.as_mut_os_string().push(".tex");
                    }
                    target == active
                        || cfg!(windows)
                            && target
                                .to_string_lossy()
                                .eq_ignore_ascii_case(&active.to_string_lossy())
                });
                let name = entry.file_name().to_string_lossy().to_lowercase();
                candidates.push((!includes, name != "main.tex", name, path));
            }
        }
        if let Some((_, _, _, path)) = candidates.into_iter().min() {
            return path;
        }
        if Some(dir) == project_root {
            break;
        }
    }
    pinned.unwrap_or(active_tex).to_owned()
}

fn collect(dir: &Path, entries: &mut Vec<PathBuf>, dirs: &mut HashSet<PathBuf>) -> io::Result<()> {
    let mut files = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    files.sort_by_cached_key(|f| f.file_name());
    for file in files {
        let ty = file.file_type()?;
        if ty.is_symlink()
            || file.file_name() == ".git"
            || file.file_name() == ".texterm-trash"
            || file.file_name() == ".texterm-trash"
        {
            continue;
        }
        let path = file.path();
        entries.push(path.clone());
        if ty.is_dir() {
            dirs.insert(path.clone());
            collect(&path, entries, dirs)?
        }
    }
    Ok(())
}
impl Project {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        let mut project = Self {
            key: root.canonicalize()?.to_string_lossy().into_owned(),
            project_root: Some(root),
            ..Default::default()
        };
        project.refresh()?;
        let mut candidates: Vec<_> = project
            .entries
            .iter()
            .filter(|p| tex(p) && !project.dirs.contains(*p))
            .collect();
        candidates.sort_by_cached_key(|p| {
            (
                p.components().count(),
                p.file_name().unwrap_or_default() != "main.tex",
            )
        });
        project.main_tex = candidates
            .into_iter()
            .find(|p| standalone(&source(p)))
            .cloned();
        Ok(project)
    }
    pub fn restore(&mut self, c: &mut Config) -> io::Result<()> {
        if c.remember_project_state
            && let Some(root) = &self.project_root
        {
            self.splits = SplitSizes::load(root)?;
        }
        self.restore_from(c, &config_dir().join("projects_state.toml"))
    }
    fn restore_from(&mut self, c: &mut Config, path: &Path) -> io::Result<()> {
        self.baseline = Some(Workspace::capture(c, None));
        if c.remember_project_state
            && let Some(state) = states(path)?.remove(&self.key)
        {
            state.apply(c);
            self.manual_main_tex = state
                .manual_main_tex
                .filter(|p| self.entries.contains(p) && tex(p) && !self.dirs.contains(p));
            if let Some(main) = state.main_tex
                && self.entries.contains(&main)
                && tex(&main)
                && !self.dirs.contains(&main)
            {
                self.main_tex = Some(main);
            }
        }
        Ok(())
    }
    pub fn reload_defaults(&mut self, c: &mut Config, current: &Config) {
        if self.project_root.is_some() {
            self.baseline = Some(Workspace::capture(c, None));
            if c.remember_project_state && current.remember_project_state {
                Workspace::capture(current, None).apply(c);
            }
        }
    }
    pub fn global(&self, c: &mut Config) {
        if c.remember_project_state
            && let Some(base) = &self.baseline
        {
            base.apply(c);
        }
    }
    pub fn clear_states(&mut self, all: bool, c: &Config) -> io::Result<()> {
        SplitSizes::clear(self.project_root.as_deref(), all)?;
        self.splits = SplitSizes::default();
        self.clear_from(all, c, &config_dir().join("projects_state.toml"))
    }
    fn clear_from(&mut self, all: bool, c: &Config, path: &Path) -> io::Result<()> {
        let mut remaining = if all { States::new() } else { states(path)? };
        if !all && remaining.remove(&self.key).is_none() && self.project_root.is_none() {
            return Ok(());
        }
        Self::write_states(path, &remaining)?;
        // Suppress automatic recreation until this workspace actually changes.
        let mut current = Workspace::capture(c, self.main_tex.clone());
        current.manual_main_tex = self.manual_main_tex.clone();
        self.last = Some(current);
        Ok(())
    }
    pub fn remember(&mut self, c: &Config) -> io::Result<()> {
        if self.project_root.is_none() || !c.remember_project_state {
            return Ok(());
        }
        let mut state = Workspace::capture(c, self.main_tex.clone());
        state.manual_main_tex = self.manual_main_tex.clone();
        if self.last.as_ref() == Some(&state) {
            return Ok(());
        }
        self.store(state, &config_dir().join("projects_state.toml"))
    }
    fn store(&mut self, state: Workspace, path: &Path) -> io::Result<()> {
        let mut all = states(path)?;
        all.insert(self.key.clone(), state.clone());
        Self::write_states(path, &all)?;
        self.last = Some(state);
        Ok(())
    }
    fn write_states(path: &Path, all: &States) -> io::Result<()> {
        let text = toml::to_string_pretty(all).map_err(io::Error::other)?;
        use std::io::Write;
        write_data_file(path, |file| file.write_all(text.as_bytes()))
    }
    pub fn poll(&mut self, ctx: &egui::Context) -> io::Result<HashSet<PathBuf>> {
        use notify::Watcher;
        if self.changes.is_none()
            && let Some(root) = &self.project_root
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.changes = Some(rx);
            let ctx = ctx.clone();
            let mut watcher =
                notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                    if let Ok(e) = event
                        && (matches!(
                            e.kind,
                            notify::EventKind::Create(_)
                                | notify::EventKind::Remove(_)
                                | notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
                                | notify::EventKind::Any
                        ) || e.paths.iter().any(|p| {
                            tex(p)
                                || p.extension()
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
                        }) && matches!(e.kind, notify::EventKind::Modify(_)))
                    {
                        let _ = tx.send(e.paths);
                        ctx.request_repaint();
                    }
                })
                .map_err(io::Error::other)?;
            watcher
                .watch(root, notify::RecursiveMode::Recursive)
                .map_err(io::Error::other)?;
            self.watch = Some(watcher);
        }
        if let Some(rx) = &self.changes {
            for paths in rx.try_iter() {
                self.changed_sources
                    .extend(paths.into_iter().filter(|p| tex(p)));
                self.rescan_at.get_or_insert_with(|| {
                    std::time::Instant::now() + std::time::Duration::from_millis(160)
                });
            }
        }
        if let Some(due) = self.rescan_at {
            if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                self.rescan_at = None;
                self.refresh()?;
                return Ok(std::mem::take(&mut self.changed_sources));
            }
        }
        Ok(HashSet::new())
    }
    pub fn refresh(&mut self) -> io::Result<()> {
        let mut entries = Vec::new();
        if let Some(root) = &self.project_root {
            let mut dirs = HashSet::new();
            collect(root, &mut entries, &mut dirs)?;
            self.dirs = dirs;
        }
        self.entries = entries;
        self.revision = self.revision.wrapping_add(1);
        if self
            .manual_main_tex
            .as_ref()
            .is_some_and(|path| !self.entries.contains(path))
        {
            self.manual_main_tex = None;
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn change(&mut self, op: Operation, path: &Path, name: &str) -> io::Result<PathBuf> {
        self.change_into(op, path, name, None)
    }
    pub fn overwrite(&mut self, op: Operation, base: &Path, name: &str) -> io::Result<PathBuf> {
        let _writer = crate::collab::writer::ProjectWriter::local(base)?;
        let target = base.join(name);
        if !matches!(op, Operation::File | Operation::Folder)
            || !self.entries.contains(&target)
            || target.parent() != Some(base)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let previous_main = self.main_tex.clone();
        let previous_pin = self.manual_main_tex.clone();
        let backup = self.change_into(Operation::Delete, &target, "", None)?;
        let result = self.change_into(op, base, name, None);
        if result.is_err() {
            // Restore the old entry unless a concurrent creator took its place.
            if target.try_exists()? || target.is_symlink() {
                return result;
            }
            fs::rename(backup, &target)?;
        }
        if result.is_err() || op == Operation::File && previous_pin.as_ref() == Some(&target) {
            self.main_tex = previous_main;
            self.manual_main_tex = previous_pin;
        }
        result
    }

    pub fn copy_into(&self, source: &Path, directory: &Path) -> io::Result<PathBuf> {
        let root = self.project_root.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let base = root.canonicalize()?;
        let original = source.canonicalize()?;
        let destination = directory.canonicalize()?;
        if !self.entries.iter().any(|entry| entry == source)
            || !original.starts_with(&base)
            || !destination.starts_with(&base)
            || destination.starts_with(&original)
            || directory.is_symlink()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = source.is_file();
        let name = source.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let mut target = directory.join(name);
        let mut index = 0u64;
        while target.try_exists()? || target.is_symlink() {
            index += 1;
            let mut copy = if file {
                source.file_stem().unwrap()
            } else {
                name
            }
            .to_owned();
            copy.push("_copy");
            if index > 1 {
                copy.push(index.to_string());
            }
            if file && let Some(extension) = source.extension() {
                copy.push(".");
                copy.push(extension);
            }
            target = directory.join(copy);
        }
        let _writer = crate::collab::writer::ProjectWriter::local(directory)?;
        copy_entry(source, &target)?;
        Ok(target)
    }

    pub fn change_into(
        &mut self,
        op: Operation,
        path: &Path,
        name: &str,
        destination: Option<&Path>,
    ) -> io::Result<PathBuf> {
        let root = self.project_root.as_ref().ok_or(io::ErrorKind::NotFound)?;
        if !path.starts_with(root)
            || path.is_symlink()
            || !path.canonicalize()?.starts_with(root.canonicalize()?)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if op != Operation::Delete
            && (!matches!(
                Path::new(name).components().collect::<Vec<_>>().as_slice(),
                [Component::Normal(_)]
            ) || name.contains(['/', '\\', ':'])
                || name.trim().is_empty())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let _writer = crate::collab::writer::ProjectWriter::local(path)?;
        let _destination = destination
            .map(crate::collab::writer::ProjectWriter::local)
            .transpose()?;
        let target = match op {
            Operation::File | Operation::Folder => {
                let target = path.join(name);
                if target.try_exists()? {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                if op == Operation::File {
                    fs::File::create_new(&target)?;
                } else {
                    fs::create_dir(&target)?;
                }
                target
            }
            Operation::Rename | Operation::Delete => {
                if path == root {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                let target = if op == Operation::Rename {
                    if let Some(dir) = destination {
                        if !dir.is_dir()
                            || !dir.starts_with(root)
                            || !dir.canonicalize()?.starts_with(root.canonicalize()?)
                            || dir.canonicalize()?.starts_with(path.canonicalize()?)
                        {
                            return Err(io::ErrorKind::InvalidInput.into());
                        }
                        dir.join(name)
                    } else {
                        path.with_file_name(name)
                    }
                } else {
                    let trash = root.join(".texterm-trash");
                    if trash.is_symlink() {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    fs::create_dir_all(&trash)?;
                    let id = tempfile::Builder::new()
                        .prefix("deleted-")
                        .tempdir_in(trash)?
                        .keep();
                    id.join(path.file_name().unwrap())
                };
                if target.try_exists()? {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                fs::rename(path, &target)?;
                for main in [&mut self.main_tex, &mut self.manual_main_tex] {
                    if let Some(relative) = main.as_ref().and_then(|p| p.strip_prefix(path).ok()) {
                        *main = (op == Operation::Rename).then(|| {
                            if relative.as_os_str().is_empty() {
                                target.clone()
                            } else {
                                target.join(relative)
                            }
                        });
                    }
                }
                target
            }
        };
        Ok(target)
    }
}
fn copy_entry(source: &Path, target: &Path) -> io::Result<()> {
    let metadata = source.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    if metadata.is_file() {
        let mut input = fs::File::open(source)?;
        let mut output = fs::File::create_new(target)?;
        io::copy(&mut input, &mut output)?;
    } else if metadata.is_dir() {
        fs::create_dir(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_entry(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
    File,
    Folder,
    Rename,
    Delete,
}

#[test]
fn recursive_copy_avoids_overwrite_and_descendants() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("chapters");
    fs::create_dir_all(dir.join("nested")).unwrap();
    let file = dir.join("nested/file.tex");
    fs::write(&file, "sample").unwrap();
    let project = Project::open(root.path().to_owned()).unwrap();
    assert!(project.copy_into(&dir, &dir.join("nested")).is_err());
    let copy = project.copy_into(&dir, root.path()).unwrap();
    assert_eq!(
        fs::read_to_string(copy.join("nested/file.tex")).unwrap(),
        "sample"
    );
    for name in ["file_copy.tex", "file_copy2.tex"] {
        let target = project.copy_into(&file, file.parent().unwrap()).unwrap();
        assert_eq!(target.file_name().unwrap(), name);
    }
    assert_eq!(
        project.copy_into(&file, root.path()).unwrap(),
        root.path().join("file.tex")
    );
}

#[test]
fn project_main_follows_renames_and_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("chapter.tex"), r"% \documentclass{book}").unwrap();
    fs::write(root.join("root.tex"), r"\documentclass{book}").unwrap();
    let mut p = Project::open(root.into()).unwrap();
    assert_eq!(p.main_tex, Some(root.join("root.tex")));
    let target = p
        .change(Operation::Rename, &root.join("root.tex"), "renamed.tex")
        .unwrap();
    assert_eq!(p.main_tex, Some(target.clone()));
    assert!(p.change(Operation::File, root, "../escape.tex").is_err());
    p.change(Operation::Delete, &target, "").unwrap();
    p.refresh().unwrap();
    assert!(p.main_tex.is_none());
    assert_eq!(p.entries, vec![root.join("chapter.tex")]);
}

pub fn build_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    [
        ".aux",
        ".log",
        ".out",
        ".toc",
        ".bbl",
        ".blg",
        ".synctex.gz",
        ".fls",
        ".fdb_latexmk",
        ".nav",
        ".snm",
        ".lof",
        ".lot",
        ".bcf",
        ".run.xml",
    ]
    .iter()
    .any(|suffix| name.ends_with(suffix))
}
#[test]
fn moving_folder_tracks_main_and_protects_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let from = root.join("one");
    let to = root.join("two");
    fs::create_dir(&from).unwrap();
    fs::create_dir(&to).unwrap();
    fs::write(from.join("main.tex"), r"\documentclass{book}").unwrap();
    let mut p = Project::open(root.into()).unwrap();
    assert!(
        p.change_into(Operation::Rename, &from, "one", Some(&from))
            .is_err()
    );
    p.change_into(Operation::Rename, &from, "one", Some(&to))
        .unwrap();
    assert_eq!(p.main_tex, Some(to.join("one/main.tex")));
    assert!(
        p.change_into(Operation::Rename, &to.join("one"), "one", Some(&to))
            .is_err()
    );
    assert!(build_file(Path::new("main.synctex.gz")));
    assert!(!build_file(Path::new("main.tex")));
}

#[test]
fn notify_batches_only_tex_reload_paths() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut project = Project {
        changes: Some(rx),
        rescan_at: Some(std::time::Instant::now()),
        ..Default::default()
    };
    let path = PathBuf::from("ç ã é 🙂.TeX");
    tx.send(vec![path.clone(), PathBuf::from("other.bib")])
        .unwrap();
    tx.send(vec![path.clone()]).unwrap();
    let ctx = egui::Context::default();
    assert_eq!(project.poll(&ctx).unwrap(), HashSet::from([path]));
    assert!(project.poll(&ctx).unwrap().is_empty());
}

#[test]
fn workspace_roundtrip_isolated_by_root() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("projects_state.toml");
    let root = tmp.path().join("first");
    fs::create_dir(&root).unwrap();
    let main = root.join("chapter.tex");
    fs::write(&main, "").unwrap();
    let mut project = Project::open(root.clone()).unwrap();
    let config = Config {
        project_tree_width: 415.,
        show_project_tree: true,
        hide_build_files: true,
        word_wrap: true,
        ..Config::default()
    };

    project
        .store(Workspace::capture(&config, Some(main.clone())), &path)
        .unwrap();
    let mut restored = Config::default();
    Project::open(tmp.path().into())
        .unwrap()
        .restore_from(&mut restored, &path)
        .unwrap();
    assert!(!restored.show_project_tree);
    let mut reopened = Project::open(root).unwrap();
    reopened.restore_from(&mut restored, &path).unwrap();
    assert_eq!(reopened.main_tex, Some(main));
    assert_eq!(restored, config);
    reopened.global(&mut restored);
    assert_eq!(restored, Config::default());
    restored.remember_project_state = false;
    reopened.restore_from(&mut restored, &path).unwrap();
    assert!(!restored.show_project_tree);
}

#[test]
fn manual_main_is_local_and_yields_to_an_explicit_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let folder = root.join("part");
    fs::create_dir(&folder).unwrap();
    let active = folder.join("chapter.tex");
    let local = folder.join("local.tex");
    let pin = root.join("other.tex");
    fs::write(&pin, r"\documentclass{report}").unwrap();
    fs::write(&active, r"\documentclass{subfiles}").unwrap();
    assert_eq!(resolve_main_tex(&active, Some(root), Some(&pin)), pin);
    fs::write(&local, r"\documentclass{book}").unwrap();
    assert_eq!(resolve_main_tex(&active, Some(root), Some(&pin)), local);
    fs::write(&active, r"\documentclass{article}").unwrap();
    assert_eq!(resolve_main_tex(&active, Some(root), Some(&pin)), active);
    assert_eq!(resolve_main_tex(&active, Some(root), Some(&local)), local);
    fs::write(
        &active,
        "% !TEX root = ../other.tex\n\\documentclass{article}",
    )
    .unwrap();
    assert_eq!(resolve_main_tex(&active, Some(root), Some(&local)), pin);
    let mut p = Project::open(root.to_owned()).unwrap();
    let state_path = root.join("state.toml");
    let state = Workspace {
        manual_main_tex: Some(local.clone()),
        ..Workspace::default()
    };

    p.store(state, &state_path).unwrap();
    p.restore_from(&mut Config::default(), &state_path).unwrap();
    assert_eq!(p.manual_main_tex, Some(local.clone()));
    let moved = p.change(Operation::Rename, &local, "renamed.tex").unwrap();
    assert_eq!(p.manual_main_tex, Some(moved));
}

#[test]
fn nearest_document_prefers_includes_and_respects_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sub = root.join("book");
    let parts = sub.join("parts");
    fs::create_dir_all(&parts).unwrap();
    let active = parts.join("ch.tex");
    fs::write(&active, r"\documentclass[../main.tex]{subfiles}").unwrap();
    let resolve = || resolve_main_tex(&active, Some(root), None);
    fs::write(root.join("main.tex"), r"\documentclass{book}").unwrap();
    assert_eq!(resolve_main_tex(&active, Some(&sub), None), active);
    assert_eq!(resolve(), root.join("main.tex"));
    fs::write(
        sub.join("a.tex"),
        r"\documentclass{article} % \include{parts/ch}",
    )
    .unwrap();
    assert_eq!(resolve(), sub.join("a.tex"));
    fs::write(sub.join("main.tex"), r"\documentclass{report}").unwrap();
    assert_eq!(resolve(), sub.join("main.tex"));
    fs::write(
        sub.join("z.tex"),
        r"\documentclass{article}\input{./parts/ch}",
    )
    .unwrap();
    assert_eq!(resolve(), sub.join("z.tex"));
    fs::write(&active, r"\documentclass{book}").unwrap();
    assert_eq!(resolve(), active);
    fs::write(
        &active,
        "% !TEX root = ../../main.tex\n\\documentclass{book}",
    )
    .unwrap();
    assert_eq!(resolve(), root.join("main.tex"));
}

#[test]
fn image_preferences_and_state_removal_are_project_scoped() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("states.toml");
    let mut project = Project::open(tmp.path().to_owned()).unwrap();
    let c = Config {
        image_default_dir: "figs".into(),
        image_default_width: "0.32".into(),
        image_placement: "H".into(),
        image_include_caption: false,
        image_include_label: false,
        ..Default::default()
    };
    project.store(Workspace::capture(&c, None), &path).unwrap();
    let mut restored = Config::default();
    project.restore_from(&mut restored, &path).unwrap();
    assert_eq!(restored, c);
    project.global(&mut restored);
    assert_eq!(restored, Config::default());
    let mut other = Project {
        key: "other".into(),
        ..Default::default()
    };
    other.store(Workspace::default(), &path).unwrap();
    project.clear_from(false, &c, &path).unwrap();
    assert_eq!(states(&path).unwrap().len(), 1);
    project.clear_from(true, &c, &path).unwrap();
    assert!(states(&path).unwrap().is_empty());
}
