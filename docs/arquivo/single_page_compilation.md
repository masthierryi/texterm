# Compile Current Page

This archive describes the implementation immediately before removal. It let an author check edits on a target PDF sheet in one TeX pass. A successful preview wrote `<cache_dir>/single_page.pdf` and kept `<main>.pdf` intact. It reconstructed source from the last SyncTeX index, so the result could differ from a full build.

## Invocation and target selection

- `src/keybinds.rs` supplied the global `compile_current_page` default `Shift+F6`, registered the action and added the key during settings migration. `Action::CurrentPage` in `src/editor/keymap.rs` used `Strings.current_page`. The LaTeX menu placed it between Draft Run and Full Run. The keyboard shortcuts modal listed it in the build group. The separate PDF cheatsheet and generic help had no dedicated entry.
- `src/pdf_viewer/selection.rs` offered the command in the right-click menu for a loaded document backed by a TeX source. `ViewerEvent::CurrentPage` explicitly requested the viewer target. Keyboard and LaTeX menu dispatch used the viewer when visible and focused.
- `Texterm::current_page` captured the path and zero-based cursor line of `buffers[0]`. With the compiled tab selected, `PdfView::active_page` returned the original preview index or the current position of the loaded PDF. Otherwise the page was unspecified. `BuildMode::CurrentPage { active, line, page }` entered the usual save and background build flow.

## Mapping a sheet to source

`Index::load` preferred the cached main `.synctex.gz` and fell back to the file beside the main source. The parser resolved input tags to TeX files, converted one-based sheet and line records to zero-based indices and mapped the precompiled body back to the main file. An explicit viewer index took priority. Otherwise `forward(active, line, 0, 1, String::new())` chose the closest recorded source position.

`page_source_spans(page)` grouped nodes on that sheet by resolved path in first-seen order. Each tuple held a file and its inclusive minimum and maximum line numbers. Disjoint ranges in one file became one span. `balanced_lines` created a temporary TeX buffer and reused the live analyzer. `Analyzer::block_lines` selected multiline pairs for braces, `$`, `$$`, `\[ ... \]`, `\( ... \)` and matched `\begin{...}` / `\end{...}` environments except `document`. This covered nested equations, lists, floats, TikZ and listings. The scanner handled comments, escapes and literal regions. The algorithm extended either end to include each overlapping pair until the interval stopped changing. Unmatched delimiters had no pair to expand.

## Build and output isolation

The runner acquired the usual per-document cache lock. `build_steps` chose only the first supported LaTeX engine, reporting `[1/1]`. No format dump, Biber or rerun was scheduled. TikZ setup still applied when enabled. `Cache::preview_pdf` chose `single_page_preview.pdf` if the main stem was already `single_page` (case insensitive). The chosen stem controlled `-jobname`, generated files and log parsing. Both paths seeded a matching `.bbl` from the main cache when present and removed stale copies otherwise.

### Direct include

The preparer masked comments and scanned the main source for a direct `\include` whose normalized path matched the active file, adding a missing `.tex` extension for comparison. With an explicit viewer page, that file also had to appear in its spans. The runner copied the main `.aux` to the preview job, then injected `\includeonly{relative-name}\nofiles` before inputting the original main source. LaTeX could read saved chapter checkpoints and labels without rewriting chapter auxiliaries. The selected include could produce multiple sheets.

### Source wrapper

Otherwise the preparer cleared the preview job's stale `.aux` and generated `<cache_dir>/single_page.tex` using the main preamble up to the first uncommented document opening. The skeleton used forward slashes and one-based `N = index + 1`.

```tex
% Main preamble
\makeatletter\InputIfFileExists{<cache_dir>/<main>.aux}{}{}\makeatother
\begin{document}
\setcounter{page}{N}
% Balanced source slices
\end{document}
```

The auxiliary input restored available reference and citation data. Only sources under the main directory contributed slices. The preparer trimmed document boundaries, started with the main slice, recursively substituted mapped children at input sites and appended remaining slices in sheet order. It consumed each slice once. It recorded generated start line, original path and source start line for each fragment. Diagnostics used the last applicable mapping and the line offset. Pagination, float placement and counters depended on the available context and could drift after edits.

An unreadable index, missing target, empty spans, absent document opening or empty reconstruction returned no plan. `Strings.page_fallback` logged the switch to Draft Run. That fallback followed ordinary Draft publication rules and could replace the main PDF. File preparation errors propagated. `Strings.page_engine` supplied the missing-engine error shared with Draft.

## Viewer lifecycle

After verifying the cached PDF, the runner emitted `Progress::Preview(index)` and returned before normal PDF publication. On successful completion the app stored the main path and index, cleared the external tab selection and SyncTeX index, showed the viewer and reloaded it. Only the matching compiled tab used the cached PDF. `PdfView::set_preview` reset the scroll ratio and opened local page zero. `Strings.preview_badge` rendered `[Page N Preview]` beside the ordinary page count.

Inverse sync added the original sheet index to the local page before searching the main index. Forward sync cleared the preview before navigating. Cleaning the build cache cleared it too. Successful Full Run or Draft Run supplied no preview index, restoring the main PDF and original page position. Standalone PDF tabs and Fast Mode were separate features.

## Regression coverage

Tests exercised compressed sheet records, nested math and literal blocks, missing SyncTeX, input order, diagnostic remapping, menu and shortcut dispatch, and single-engine selection. LuaLaTeX with fontspec verified a second-sheet wrapper and a resolved reference. pdfLaTeX verified chapter and page counters, skipped includes and unchanged auxiliary files. Both integration paths checked the published PDF bytes.

## Archived preparation module and tests

The following is the original `src/compiler/page.rs`. It depended on the runner, preamble scanner and SyncTeX helpers described above.

```rust
use super::{Cache, Diagnostic, preamble};
use crate::compiler::synctex::{Index, balanced_lines};
use regex::Regex;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

static BEGIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\begin\s*\{document\}").unwrap());
static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\end\s*\{document\}").unwrap());
use preamble::INPUT;

struct Slice {
    file: PathBuf,
    first: usize,
    text: String,
}

fn input_path(parent: &Path, name: &str) -> PathBuf {
    let mut path = parent.join(name);
    if path.extension().is_none() {
        path.set_extension("tex");
    }
    crate::project::normalize(&path)
}

pub(super) struct Preview {
    pub index: usize,
    pub include: Option<String>,
    // First generated line, original file and first source line for each slice.
    origins: Vec<(usize, PathBuf, usize)>,
}

impl Preview {
    fn write_slice(
        &mut self,
        parent: &Path,
        slices: &mut Vec<Slice>,
        index: usize,
        wrapper: &mut String,
        generated: &mut usize,
    ) {
        let slice = slices.remove(index);
        let masked = preamble::code(&slice.text);
        let mut offset = 0;
        let mut origin = slice.first;
        // Insert mapped children in source order. A complete \input would
        // duplicate mapped text and typeset material from other sheets.
        for capture in INPUT.captures_iter(&masked) {
            let span = capture.get(0).unwrap();
            let before = &slice.text[offset..span.start()];
            self.append(wrapper, generated, &slice.file, origin, before);
            let name = capture
                .get(2)
                .or_else(|| capture.get(3))
                .unwrap()
                .as_str()
                .trim()
                .trim_matches('"');
            let path = input_path(parent, name);
            if let Some(child) = slices.iter().position(|s| s.file == path) {
                self.write_slice(parent, slices, child, wrapper, generated);
            }
            origin += slice.text[offset..span.end()].matches('\n').count();
            offset = span.end();
        }
        self.append(
            wrapper,
            generated,
            &slice.file,
            origin,
            &slice.text[offset..],
        );
    }

    fn append(
        &mut self,
        wrapper: &mut String,
        generated: &mut usize,
        file: &Path,
        origin: usize,
        text: &str,
    ) {
        if text.trim().is_empty() {
            return;
        }
        self.origins.push((*generated, file.to_owned(), origin));
        *generated += text.matches('\n').count();
        wrapper.push_str(text);
        if !text.ends_with('\n') {
            wrapper.push('\n');
            *generated += 1;
        }
    }

    pub fn remap(&self, issue: &mut Diagnostic) {
        if let Some((start, file, line)) =
            self.origins.iter().rev().find(|(n, ..)| *n <= issue.line)
        {
            issue.path = Some(file.clone());
            issue.line = line + (issue.line - start);
        }
    }
}

fn seed(cache: &Cache, extension: &str, copy: bool) -> io::Result<()> {
    let source = cache.output().with_extension(extension);
    let target = cache.preview_pdf().with_extension(extension);
    if copy && source.is_file() {
        fs::copy(source, target)?;
    } else if target.try_exists()? {
        fs::remove_file(target)?;
    }
    Ok(())
}

pub(super) fn prepare(
    cache: &Cache,
    active: &Path,
    line: usize,
    page: Option<usize>,
) -> io::Result<Option<Preview>> {
    let main = &cache.source;
    let parent = main.parent().unwrap_or(Path::new("."));
    let Ok(sync) = Index::load(main, Some(cache), cache.root.as_deref()) else {
        return Ok(None);
    };
    let Some(index) = page.or_else(|| {
        sync.forward(active, line, 0, 1, String::new())
            .map(|d| d.page)
    }) else {
        return Ok(None);
    };
    let spans = sync.page_source_spans(index);
    if spans.is_empty() {
        return Ok(None);
    }
    let source = fs::read_to_string(main)?;
    let code = preamble::code(&source);
    let Some(begin) = BEGIN.find(&code) else {
        return Ok(None);
    };
    let include = INPUT.captures_iter(&code).find_map(|c| {
        let name = c
            .get(2)
            .or_else(|| c.get(3))?
            .as_str()
            .trim()
            .trim_matches('"');
        (&c[1] == "include"
            && input_path(parent, name) == active
            && (page.is_none() || spans.iter().any(|(file, ..)| file == active)))
        .then(|| name.to_owned())
    });
    let mut preview = Preview {
        index,
        include,
        origins: Vec::new(),
    };
    // The include branch uses the kernel's ordinary checkpoint loader. Isolate
    // the preview job and never let it write the full build's chapter files.
    seed(cache, "aux", preview.include.is_some())?;
    seed(cache, "bbl", true)?;
    if preview.include.is_some() {
        return Ok(Some(preview));
    }

    let aux = cache
        .output()
        .with_extension("aux")
        .to_string_lossy()
        .replace('\\', "/");
    let mut wrapper = format!(
        r"{}
\makeatletter\InputIfFileExists{{{aux}}}{{}}{{}}\makeatother
\begin{{document}}
\setcounter{{page}}{{{}}}
",
        &source[..begin.start()],
        index + 1
    );
    let mut generated = wrapper.lines().count() + 1;
    let mut slices = Vec::new();
    for (file, first, last) in spans {
        if !file.starts_with(parent) {
            continue;
        }
        let text = fs::read_to_string(&file)?;
        let (first, last) = balanced_lines(&text, first, last);
        let mut slice = text
            .lines()
            .skip(first)
            .take(last - first + 1)
            .collect::<Vec<_>>()
            .join("\n");
        let mut origin = first + 1;
        if file == *main {
            let masked = preamble::code(&slice);
            if let Some(end) = END.find(&masked) {
                slice.truncate(end.start());
            }
            if let Some(begin) = BEGIN.find(&preamble::code(&slice)) {
                origin += slice[..begin.end()].matches('\n').count();
                slice.drain(..begin.end());
            } else if first < code[..begin.start()].matches('\n').count() {
                continue;
            }
        }
        slices.push(Slice {
            file,
            first: origin,
            text: slice,
        });
    }
    if let Some(i) = slices.iter().position(|s| &s.file == main) {
        preview.write_slice(parent, &mut slices, i, &mut wrapper, &mut generated);
    }
    while !slices.is_empty() {
        preview.write_slice(parent, &mut slices, 0, &mut wrapper, &mut generated);
    }
    if preview.origins.is_empty() {
        return Ok(None);
    }
    wrapper.push_str("\\end{document}\n");
    fs::write(cache.preview_pdf().with_extension("tex"), wrapper)?;
    Ok(Some(preview))
}

#[test]
fn wrapper_respects_nested_input_order_and_source_lines() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.tex");
    let child = dir.path().join("child.tex");
    let cache = Cache {
        source: main.clone(),
        directory: dir.path().join("cache"),
        mode: super::BuildMode::CurrentPage {
            active: main.clone(),
            line: 2,
            page: None,
        },
        root: None,
    };
    fs::create_dir(&cache.directory).unwrap();
    fs::write(
        &main,
        r"\documentclass{article}
\begin{document}
Before
\input{child}
After
\end{document}",
    )
    .unwrap();
    fs::write(
        &child,
        "Ignored\n\\begin{align}\nx=y\n\\end{align}\nIgnored",
    )
    .unwrap();
    assert!(prepare(&cache, &main, 2, None).unwrap().is_none());
    let file = fs::File::create(cache.synctex(&main).unwrap()).unwrap();
    let mut gzip = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    gzip.write_all(
        b"Input:1:./main.tex\nInput:2:./child.tex\n{2\nx1,3:0,0\nx2,3:0,1\nx1,5:0,2\n}2\n",
    )
    .unwrap();
    gzip.finish().unwrap();
    let preview = prepare(&cache, &main, 2, None).unwrap().unwrap();
    let text = fs::read_to_string(cache.directory.join("single_page.tex")).unwrap();
    assert!(text.contains(r"\setcounter{page}{2}"));
    assert!(text.contains("Before\n\\begin{align}\nx=y\n\\end{align}"));
    assert!(text.find("After").unwrap() > text.find("x=y").unwrap());
    assert!(!text.contains("Ignored"));
    let mut issue = Diagnostic {
        path: None,
        line: text.lines().position(|line| line == "x=y").unwrap() + 1,
        column: 1,
        warning: false,
        message: String::new(),
        compiler: true,
        length: 1,
    };
    preview.remap(&mut issue);
    assert_eq!(issue.path, Some(child));
    assert_eq!(issue.line, 3);
}
```
