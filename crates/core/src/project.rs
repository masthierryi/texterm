//! The open folder: its files, the main document and what is remembered of it.
//!
//! The idea: the list of files is read once and kept; the tree, the search and the
//! compiler read the list, not the disk. The main document is the one the person pinned
//! or, without that, the one the LaTeX of the open file says. A folder that cannot be
//! read does not hide the rest.
//!
//! In: a folder. Out: `Project`, and the operations of the tree (create, move, delete).
use crate::config::{Config, SplitSizes};
use crate::files::{folders::config_dir, paths::normalize, watch::FileWatch, write_data_file};
use crate::format::Format;
use crate::latex::{included_files, root_directive, standalone, strip_comments};
use std::collections::{BTreeMap, HashSet};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Workspace {
    view: Option<crate::workspace::View>,
    #[serde(default)]
    editor_font_size: Option<f32>,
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
    tex_distribution: Option<String>,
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
            view: None,
            editor_font_size: Some(c.editor_font_size),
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
            tex_distribution: c.project_tex_distribution.clone(),
            main_tex,
            manual_main_tex: None,
        }
    }
    fn apply(&self, c: &mut Config) {
        if let Some(size) = self.editor_font_size.filter(|size| size.is_finite()) {
            c.editor_font_size = size.clamp(8., 36.);
        }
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
        c.project_tex_distribution = self.tex_distribution.clone();
        c.project_tree_width = c.project_tree_width.clamp(160., 560.);
    }
}
const SCHEMA: i64 = 1;
type States = BTreeMap<String, Workspace>;
fn states(path: &Path) -> io::Result<States> {
    if !path.try_exists()? {
        return Ok(States::new());
    }
    let opened = crate::files::schema::open(path, SCHEMA, |old| {
        let mut table = old
            .and_then(|s| s.parse::<toml::Table>().ok())
            .unwrap_or_default();
        table.insert(crate::files::schema::KEY.into(), SCHEMA.into());
        table.to_string()
    })?;
    let mut table = toml::from_str::<toml::Table>(&opened.text).map_err(io::Error::other)?;
    table.remove(crate::files::schema::KEY);
    table.try_into().map_err(io::Error::other)
}
#[derive(Default)]
pub struct Project {
    pub splits: SplitSizes,
    pub view: Option<crate::workspace::View>,
    pub project_root: Option<PathBuf>,
    pub main_tex: Option<PathBuf>,
    pub manual_main_tex: Option<PathBuf>,
    pub revision: u64,
    pub entries: Vec<PathBuf>,
    pub dirs: HashSet<PathBuf>,
    key: String,
    baseline: Option<Workspace>,
    last: Option<Workspace>,
    watch: Option<FileWatch>,
    watch_started: bool,
    rescan_at: Option<std::time::Instant>,
    changed_sources: HashSet<PathBuf>,
}
const TRASH: &str = ".texterm-trash";
/// They are never shown nor searched. The last one comes from versions called termtex.
pub const IGNORED_FOLDERS: [&str; 3] = [".git", TRASH, ".termtex-trash"];

pub fn tex(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tex"))
}

/// What compiles to a PDF.
pub fn compiles(p: &Path) -> bool {
    let format = Format::of(p);
    format.compiles() && (format != Format::Latex || tex(p))
}
/// The document that `path`, which is not LaTeX, belongs to: the chosen main one, if of
/// the same format, or itself.
pub fn main_document(path: &Path, chosen: Option<&Path>) -> PathBuf {
    let format = Format::of(path);
    chosen
        .filter(|main| Format::of(main) == format && main.is_file())
        .unwrap_or(path)
        .to_owned()
}

/// The document that generated `pdf`, by the name.
pub fn source_of(pdf: &Path) -> PathBuf {
    ["tex", "typ", "md", "markdown"]
        .map(|extension| pdf.with_extension(extension))
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| pdf.with_extension("tex"))
}

fn source(path: &Path) -> String {
    strip_comments(&fs::read_to_string(path).unwrap_or_default())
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
    let Some(parent) = active_tex.parent() else {
        return active_tex.to_owned();
    };
    let pinned = manual_main_tex.filter(|p| tex(p) && p.is_file());
    if let Some(text) = source_text {
        if let Some(root) = root_directive(text) {
            return normalize(&parent.join(root.trim_matches(['"', '\''])));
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
                let includes = included_files(&code).any(|name| {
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
                // Outside a project, the folders above may have documents with no
                // relation.
                if !includes && project_root.is_none() && dir != parent {
                    continue;
                }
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
        if ty.is_symlink() || IGNORED_FOLDERS.iter().any(|name| file.file_name() == *name) {
            continue;
        }
        let path = file.path();
        entries.push(path.clone());
        if ty.is_dir() {
            dirs.insert(path.clone());
            // A folder that cannot be read does not hide the rest of the project.
            let _ = collect(&path, entries, dirs);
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
            .filter(|p| compiles(p) && !project.dirs.contains(*p))
            .collect();
        // LaTeX says which file is the document. In the others it is the name, and a
        // README is not one.
        candidates.sort_by_cached_key(|p| {
            let is_named = |name: &str| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(name));
            (
                Format::of(p) as u8,
                is_named("readme"),
                p.components().count(),
                !is_named("main"),
            )
        });
        project.main_tex = candidates
            .into_iter()
            .find(|p| !tex(p) || standalone(&source(p)))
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
        // It belongs to the folder that was open.
        c.project_tex_distribution = None;
        self.baseline = Some(Workspace::capture(c, None));
        if c.remember_project_state
            && let Some(state) = states(path)?.remove(&self.key)
        {
            state.apply(c);
            self.view = state.view;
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
        // Does not create it again by itself until this folder actually changes.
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
    pub fn remember_view(&mut self, c: &Config, view: crate::workspace::View) -> io::Result<()> {
        if self.view.as_ref() != Some(&view) {
            self.view = Some(view);
            self.last = None;
        }
        self.remember(c)
    }
    fn store(&mut self, mut state: Workspace, path: &Path) -> io::Result<()> {
        let mut all = states(path)?;
        let settings = state.clone();
        state.view = self.view.clone();
        all.insert(self.key.clone(), state);
        Self::write_states(path, &all)?;
        self.last = Some(settings);
        Ok(())
    }
    fn write_states(path: &Path, all: &States) -> io::Result<()> {
        let body = toml::to_string_pretty(all).map_err(io::Error::other)?;
        let text = format!("schema_version = {SCHEMA}\n{body}");
        use std::io::Write;
        write_data_file(path, |file| file.write_all(text.as_bytes()))
    }
    pub fn poll(&mut self, ctx: &egui::Context) -> io::Result<HashSet<PathBuf>> {
        if !self.watch_started
            && let Some(root) = &self.project_root
        {
            self.watch_started = true;
            use notify::{EventKind, event::ModifyKind};
            let bibliography = |p: &Path| {
                p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
            };
            let folder = root.join(crate::suggestions::FOLDER);
            let suggestion = move |p: &Path| p.starts_with(&folder);
            let watch = FileWatch::folder(
                root,
                notify::RecursiveMode::Recursive,
                ctx.clone(),
                move |event| match event.kind {
                    EventKind::Modify(ModifyKind::Name(_)) => true,
                    EventKind::Modify(_) => {
                        let is_ours = |p: &PathBuf| tex(p) || bibliography(p) || suggestion(p);
                        event.paths.iter().any(is_ours)
                    }
                    _ => true,
                },
            );
            self.watch = Some(watch.map_err(io::Error::other)?);
        }
        if let Some(watch) = &self.watch {
            for path in watch.changed_paths() {
                self.rescan_at.get_or_insert_with(|| {
                    std::time::Instant::now() + std::time::Duration::from_millis(160)
                });
                if tex(&path) {
                    self.changed_sources.insert(path);
                }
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
    #[cfg(any(test, feature = "testing"))]
    pub fn change(&mut self, op: Operation, path: &Path, name: &str) -> io::Result<PathBuf> {
        self.change_into(op, path, name, None)
    }
    pub fn overwrite(&mut self, op: Operation, base: &Path, name: &str) -> io::Result<PathBuf> {
        let _writer = crate::files::writer_lock::ProjectWriter::local(base)?;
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
            // Gives back the old entry, unless somebody created another in its place.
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
            || !destination.is_dir()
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
        let _writer = crate::files::writer_lock::ProjectWriter::local(directory)?;
        // Read the whole tree before creating anything under it. In particular the
        // destination cannot occur in its own list of children.
        let mut entries = Vec::new();
        snapshot(source, &target, &mut entries)?;
        for (from, to, dir) in entries {
            if dir {
                fs::create_dir(to)?;
            } else {
                let mut input = fs::File::open(from)?;
                let mut output = fs::File::create_new(to)?;
                io::copy(&mut input, &mut output)?;
            }
        }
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
        let _writer = crate::files::writer_lock::ProjectWriter::local(path)?;
        let _destination = destination
            .map(crate::files::writer_lock::ProjectWriter::local)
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
                    let trash = root.join(TRASH);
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
fn snapshot(
    source: &Path,
    target: &Path,
    entries: &mut Vec<(PathBuf, PathBuf, bool)>,
) -> io::Result<()> {
    let metadata = source.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    entries.push((source.into(), target.into(), metadata.is_dir()));
    if metadata.is_dir() {
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            snapshot(&entry.path(), &target.join(entry.file_name()), entries)?;
        }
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
fn recursive_copy_snapshots_descendants() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("chapters");
    fs::create_dir_all(dir.join("nested")).unwrap();
    let file = dir.join("nested/file.tex");
    fs::write(&file, "sample").unwrap();
    let project = Project::open(root.path().to_owned()).unwrap();
    for destination in [&dir, &dir.join("nested")] {
        let child = project.copy_into(&dir, destination).unwrap();
        assert_eq!(
            fs::read_to_string(child.join("nested/file.tex")).unwrap(),
            "sample"
        );
        assert!(
            !child
                .join(destination.strip_prefix(&dir).unwrap())
                .join("chapters")
                .exists()
        );
    }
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
fn poll_reports_each_changed_tex_file_once() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let path = root.join("ç ã é 🙂.TeX");
    fs::write(&path, "").unwrap();
    let mut project = Project {
        project_root: Some(root.clone()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    assert!(project.poll(&ctx).unwrap().is_empty());
    fs::write(&path, "novo").unwrap();
    fs::write(root.join("other.bib"), "").unwrap();
    let mut changed = HashSet::new();
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        changed.extend(project.poll(&ctx).unwrap());
    }
    assert_eq!(changed, HashSet::from([path]));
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
        show_project_tree: false,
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
    assert!(restored.show_project_tree);
    let mut reopened = Project::open(root).unwrap();
    reopened.restore_from(&mut restored, &path).unwrap();
    assert_eq!(reopened.main_tex, Some(main));
    assert_eq!(restored, config);
    reopened.global(&mut restored);
    assert_eq!(restored, Config::default());
    restored.remember_project_state = false;
    reopened.restore_from(&mut restored, &path).unwrap();
    assert!(restored.show_project_tree);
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

#[test]
fn unrelated_documents_above_are_not_the_main_file() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("capítulos")).unwrap();
    let part = root.join("capítulos/um.tex");
    fs::write(&part, "texto").unwrap();
    let other = root.join("outro.tex");
    fs::write(&other, r"\documentclass{article}").unwrap();
    assert_eq!(resolve_main_tex(&part, None, None), part);
    assert_eq!(resolve_main_tex(&part, Some(root), None), other);
    fs::write(&other, r"\documentclass{article}\input{capítulos/um}").unwrap();
    assert_eq!(resolve_main_tex(&part, None, None), other);
}

#[test]
fn workspace_upgrade_keeps_previous_settings_and_a_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("projects_state.toml");
    let old = "[book]\nword_wrap = false\nproject_tree_width = 333.0\n";
    fs::write(&file, old).unwrap();
    let state = states(&file).unwrap().remove("book").unwrap();
    assert!(!state.word_wrap);
    assert_eq!(state.project_tree_width, 333.);
    assert_eq!(state.editor_font_size, None);
    assert_eq!(
        fs::read_to_string(tmp.path().join("projects_state.toml.v0.bak")).unwrap(),
        old
    );
    assert_eq!(states(&file).unwrap().len(), 1);
}
