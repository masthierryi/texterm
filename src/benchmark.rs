//! Measures the editor with a real document, without a window: `texterm --bench
//! thesis.tex`.
//!
//! The idea: to measure what the person waits for (reading the settings, drawing Fast
//! Mode, compiling from nothing and again), five times each, and tell the median. In: a
//! `.tex`. Out: a table in Markdown, with the machine and the version.
use std::{fs, io, path::Path, time::Instant};

pub fn source(path: &Path) -> io::Result<String> {
    fn expand(path: &Path, stack: &mut Vec<std::path::PathBuf>) -> io::Result<String> {
        let path = path.canonicalize()?;
        if stack.contains(&path) || stack.len() >= 64 {
            return Err(io::Error::other("recursive TeX input"));
        }
        stack.push(path.clone());
        let mut output = String::new();
        for line in fs::read_to_string(&path)?.lines() {
            let trimmed = line.trim();
            let input = trimmed
                .strip_prefix("\\input{")
                .or_else(|| trimmed.strip_prefix("\\include{"));
            if let Some(name) = input.and_then(|s| s.split_once('}').map(|(name, _)| name)) {
                let mut child = path.parent().unwrap().join(name);
                if child.extension().is_none() {
                    child.set_extension("tex");
                }
                output.push_str(&expand(&child, stack)?);
            } else {
                output.push_str(line);
            }
            output.push('\n');
        }
        stack.pop();
        Ok(output)
    }
    expand(path, &mut Vec::new())
}

#[cfg(windows)]
pub fn peak_rss_mb() -> Option<f64> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        faults: u32,
        peak: usize,
        working: usize,
        paged_peak: usize,
        paged: usize,
        nonpaged_peak: usize,
        nonpaged: usize,
        pagefile: usize,
        pagefile_peak: usize,
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut Counters,
            size: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
    }
    let mut counters = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        ..Default::default()
    };
    // The function writes exactly cb bytes in this C structure, of the right size.
    (unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<Counters>() as u32,
        )
    } != 0)
        .then_some(counters.peak as f64 / 1_048_576.0)
}

#[cfg(target_os = "linux")]
pub fn peak_rss_mb() -> Option<f64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .map(|kb| kb / 1024.0)
}

#[cfg(target_os = "macos")]
pub fn peak_rss_mb() -> Option<f64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // getrusage fills the structure when it succeeds; Darwin answers in bytes.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) } == 0 {
        Some(unsafe { usage.assume_init() }.ru_maxrss as f64 / 1_048_576.0)
    } else {
        None
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn peak_rss_mb() -> Option<f64> {
    None
}

fn median(mut values: [f64; 5]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[2]
}

fn measure(mut work: impl FnMut() -> io::Result<()>) -> io::Result<f64> {
    let mut times = [0.; 5];
    for time in &mut times {
        let start = Instant::now();
        work()?;
        *time = start.elapsed().as_secs_f64() * 1000.;
    }
    Ok(median(times))
}

pub fn layout(source: &str, report: bool) {
    use crate::editor::{
        buffer::{BufferKind, DocumentBuffer},
        folding::Projection,
    };
    use crate::{
        editor::heights::HeightMap,
        preview::renderer::{Preview, Style},
    };
    let mut buffer = DocumentBuffer::new(None, BufferKind::Document, source);
    // Leaves the last line, empty, active, so that the first can be a table of contents.
    buffer.move_to(buffer.len(), false);
    let mut view = Projection::new(&mut buffer);
    let mut preview = Preview::default();
    let mut cards = preview.cards(&buffer, &mut view).to_vec();
    let config = crate::config::Config::default();
    let strings = crate::i18n::Strings::load(&config.language);
    let style = Style {
        left: [true; 5],
        palette: crate::theme::palette(&config),
        font: egui::FontId::proportional(16.),
        mono: egui::FontId::proportional(16.),
        strings: &strings,
        root: None,
        parent: None,
        wrap: true,
        is_page: false,
        comment_opacity: 0.5,
        project_revision: 0,
        files: &[],
    };
    let ctx = egui::Context::default();
    let rows = view.display_line(buffer.rope().len_lines());
    let mut heights = HeightMap::new(rows, 20.);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        ui.scope(|ui| {
            preview.measure(ui, &mut cards, &style, 800., 20.);
            for card in &cards {
                let start = view.display_line(card.start);
                let end = view.display_line(card.end);
                heights.set(end, heights.block_line(end, start, end, card.height, false));
            }
            heights.commit();
        });
    });
    output.textures_delta.clear();
    if report {
        println!("height {}", heights.top(rows));
        for card in &cards {
            for target in card.outline_targets() {
                let row = view.display_line(target);
                println!(
                    "jump {} row {} source {}",
                    target + 1,
                    row + 1,
                    view.source_line(row) + 1
                );
            }
        }
    }
    std::hint::black_box((cards, heights));
}

/// A compilation as the button does it, from the document to the PDF.
fn build(main: &Path) -> io::Result<f64> {
    use crate::{
        compiler::{detect, runner},
        format::Format,
    };
    let start = Instant::now();
    let mut config = crate::config::Config::default();
    if Format::of(main) == Format::Latex {
        detect::settle(&mut config, main);
    }
    let mut cache = runner::Cache::new(main.to_owned(), runner::BuildMode::Full)?;
    cache.root = main.parent().map(Path::to_owned);
    let mut log = String::new();
    let control = runner::Control::default();
    let ctx = egui::Context::default();
    for progress in runner::start(&ctx, &config, cache, control, false) {
        match progress {
            runner::Progress::Line(line) => log += &format!("{line}\n"),
            runner::Progress::Done(Ok(true)) => {
                return Ok(start.elapsed().as_secs_f64() * 1000.);
            }
            runner::Progress::Done(Err(error)) => return Err(error),
            runner::Progress::Done(Ok(false)) => break,
            _ => {}
        }
    }
    Err(io::Error::other(log))
}

fn copy_inputs(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_symlink() {
            continue;
        }
        if entry.file_type()?.is_dir() {
            if !matches!(entry.file_name().to_str(), Some(".git" | "target")) {
                copy_inputs(&path, &to.join(entry.file_name()))?;
            }
        } else if !matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("aux" | "log" | "pdf" | "bbl" | "blg" | "fls" | "fdb_latexmk" | "toc" | "out")
        ) {
            fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

pub fn run(path: &Path) -> io::Result<()> {
    let path = path.canonicalize()?;
    let source = source(&path)?;
    println!(
        "texterm {} | OS: {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let cpu = std::env::var("PROCESSOR_IDENTIFIER")
        .ok()
        .or_else(|| {
            #[cfg(target_os = "linux")]
            {
                fs::read_to_string("/proc/cpuinfo")
                    .ok()?
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix("model name")
                            .and_then(|s| s.split_once(':'))
                            .map(|(_, s)| s.trim().to_owned())
                    })
            }
            #[cfg(not(target_os = "linux"))]
            {
                std::process::Command::new("sysctl")
                    .args(["-n", "machdep.cpu.brand_string"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            }
        })
        .unwrap_or_else(|| "unknown".into());
    println!("CPU: {cpu}\n\n| Measurement (5 runs) | Median |\n|---|---:|");
    let load = measure(|| {
        let config = fs::read_to_string(crate::config::config_path())
            .unwrap_or_else(|_| crate::config::template());
        std::hint::black_box(crate::config::Config::parse(&config).map_err(io::Error::other)?);
        let theme =
            fs::read_to_string(crate::theme::path()).unwrap_or_else(|_| crate::theme::template());
        crate::theme::Catalog::parse(&theme)?.install();
        let snippets = fs::read_to_string(crate::snippets::store::path())
            .unwrap_or_else(|_| crate::snippets::store::DEFAULT.into());
        std::hint::black_box(crate::snippets::store::SnippetStore::parse(&snippets)?);
        Ok(())
    })?;
    println!("| Config + theme + snippet load | {load:.3} ms |");
    let fast = measure(|| {
        layout(&source, false);
        Ok(())
    })?;
    println!("| Fast Mode HeightMap + math layout | {fast:.3} ms |");
    // As the program does: the automatic choice, a folder of its own and the passes TeX
    // asks for. Each time is a new project, which nobody compiled.
    let compile = || -> io::Result<[f64; 2]> {
        let folder = tempfile::Builder::new()
            .prefix("texterm-bench-")
            .tempdir()?;
        let project = folder.path().join("project");
        copy_inputs(path.parent().unwrap(), &project)?;
        let main = project.join(path.file_name().unwrap());
        let first = build(&main)?;
        let text = fs::read_to_string(&main)?;
        fs::write(&main, format!("{text}\n"))?;
        Ok([first, build(&main)?])
    };
    match (0..5).map(|_| compile()).collect::<io::Result<Vec<_>>>() {
        Ok(times) => {
            for (name, column) in [("First build", 0), ("Build after an edit", 1)] {
                let times = std::array::from_fn(|run| times[run][column]);
                println!("| {name} | {:.0} ms |", median(times));
            }
        }
        // Without TeX, the rest of the measure is still useful.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            println!("| Build | no TeX engine (skipped) |");
        }
        Err(error) => return Err(error),
    }
    let mut rss = [0.; 5];
    for value in &mut rss {
        let Some(peak) = peak_rss_mb() else {
            println!("| Peak RSS (texterm process) | unavailable |");
            return Ok(());
        };
        *value = peak;
    }
    println!("| Peak RSS (texterm process) | {:.3} MiB |", median(rss));
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn median_uses_middle_sample() {
        assert_eq!(super::median([5., 1., 4., 2., 3.]), 3.);
    }
    #[test]
    fn unicode_input_expansion() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.tex"), "\\input{chapter}").unwrap();
        std::fs::write(dir.path().join("chapter.tex"), "ç ã é 😀").unwrap();
        assert!(
            super::source(&dir.path().join("main.tex"))
                .unwrap()
                .contains("ç ã é 😀")
        );
    }
}
