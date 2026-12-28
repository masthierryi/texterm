//! The experience of Blocks: how many lines the main document has, with the files of the
//! project that it includes.
//!
//! The idea: another thread follows the inclusions, at most every two seconds. An open file
//! counts as it is in the editor, and each file counts once. In: the main document and the
//! folder of the project. Out: a number.
use crate::{format::Format, latex, project};
use ropey::Rope;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn links(format: Format, text: &str) -> Vec<PathBuf> {
    if format == Format::Latex {
        return latex::included_files(&latex::strip_comments(text))
            .map(|name| {
                let mut p = PathBuf::from(name);
                if p.extension().is_none() {
                    p.set_extension("tex");
                }
                p
            })
            .collect();
    }
    let mut paths = Vec::new();
    let mut fence = false;
    for line in text.lines().map(str::trim_start) {
        if format == Format::Markdown {
            if line.starts_with("```") || line.starts_with("~~~") {
                fence = !fence;
                continue;
            }
            if fence {
                continue;
            }
            for part in line.split("](").skip(1) {
                if let Some((dest, _)) = part.split_once(')') {
                    let name = dest
                        .split('#')
                        .next()
                        .unwrap_or_default()
                        .trim_matches(['<', '>']);
                    if !name.contains(':') {
                        paths.push(PathBuf::from(name));
                    }
                }
            }
        } else if format == Format::Typst {
            for part in line
                .split("//")
                .next()
                .unwrap_or_default()
                .split('#')
                .skip(1)
            {
                if let Some(arg) = part
                    .strip_prefix("include")
                    .or_else(|| part.strip_prefix("import"))
                    && let Some(name) = arg
                        .trim_start()
                        .strip_prefix('"')
                        .and_then(|s| s.split_once('"'))
                    && !name.0.starts_with('@')
                {
                    paths.push(PathBuf::from(name.0));
                }
            }
        }
    }
    paths
}

fn count(main: &Path, root: &Path, open: HashMap<PathBuf, Rope>) -> usize {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    let open: HashMap<_, _> = open
        .into_iter()
        .map(|(p, text)| (p.canonicalize().unwrap_or(p), text))
        .collect();
    let format = Format::of(main);
    let mut seen = HashSet::new();
    let mut pending = vec![main.to_owned()];
    let mut total = 0;
    while let Some(file) = pending.pop() {
        if !project::compiles(&file) || Format::of(&file) != format {
            continue;
        }
        let file = match file.canonicalize() {
            Ok(p) => p,
            Err(_) if open.contains_key(&file) => file,
            Err(_) => continue,
        };
        if !file.starts_with(&root) || !seen.insert(file.clone()) {
            continue;
        }
        let text = if let Some(buffer) = open.get(&file) {
            buffer.to_string()
        } else if file.is_file()
            && let Ok(text) = std::fs::read_to_string(&file)
        {
            text
        } else {
            continue;
        };
        total += text.lines().count();
        let base = if format == Format::Latex { main } else { &file };
        let dir = base.parent().unwrap_or(&root);
        for path in links(format, &text) {
            if path.is_relative() {
                pending.push(dir.join(path));
            }
        }
    }
    total
}

#[derive(Clone, Default)]
struct Snapshot {
    lines: usize,
    checked: Option<Instant>,
    running: bool,
    document: Option<Rope>,
}

pub(super) fn lines(ctx: &egui::Context, app: &super::Texterm) -> usize {
    let active = app.buffers[0].rope();
    let local =
        active.len_lines() - usize::from(active.line(active.len_lines() - 1).len_chars() == 0);
    let Some(main) = app.build_path().filter(|p| project::compiles(p)) else {
        return local;
    };
    let Some(parent) = main.parent() else {
        return local;
    };
    let root = app
        .project
        .project_root
        .as_deref()
        .filter(|r| main.starts_with(r))
        .unwrap_or(parent)
        .to_owned();
    let id = egui::Id::new(("blocks_lines", &main, &root));
    let mut state = ctx.data(|d| d.get_temp::<Snapshot>(id)).unwrap_or_default();
    if !state.running
        && state
            .checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
    {
        state.running = true;
        ctx.data_mut(|d| d.insert_temp(id, state.clone()));
        let open = app
            .buffers
            .iter()
            .filter_map(|b| Some((b.path.clone()?, b.rope().clone())))
            .collect();
        let document = Some(active.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let lines = count(&main, &root, open);
            ctx.data_mut(|d| {
                d.insert_temp(
                    id,
                    Snapshot {
                        lines,
                        checked: Some(Instant::now()),
                        running: false,
                        document,
                    },
                )
            });
            ctx.request_repaint();
        });
    }
    if !state.running
        && state
            .document
            .as_ref()
            .is_some_and(|r| !r.is_instance(active))
        && let Some(at) = state.checked
    {
        ctx.request_repaint_after(Duration::from_secs(2).saturating_sub(at.elapsed()));
    }
    if state.checked.is_some() {
        state.lines
    } else {
        local
    }
}

#[test]
fn project_lines_follow_only_the_active_main() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let main = root.join("main.tex");
    let part = root.join("part.tex");
    std::fs::write(&main, "\\input{part}\n\\include{part}\n% \\input{other}").unwrap();
    std::fs::write(&part, "old").unwrap();
    std::fs::write(root.join("other.tex"), "unrelated").unwrap();
    let open = HashMap::from([(part, Rope::from_str("new\n\\input{main}\n"))]);
    assert_eq!(count(&main, root, open), 5);
    assert_eq!(count(&root.join("other.tex"), root, HashMap::new()), 1);
}

#[test]
fn markup_follows_local_documents() {
    let dir = tempfile::tempdir().unwrap();
    for (main, part, src) in [
        ("main.typ", "part.typ", "#include \"part.typ\""),
        ("main.md", "my part.md", "[part](<my part.md>)"),
    ] {
        let path = dir.path().join(main);
        std::fs::write(&path, src).unwrap();
        std::fs::write(dir.path().join(part), "one\ntwo").unwrap();
        assert_eq!(count(&path, dir.path(), HashMap::new()), 3);
    }
}
