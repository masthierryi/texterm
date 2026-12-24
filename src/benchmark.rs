//! Mede o editor com um documento real, sem janela: `texterm --bench tese.tex`.
//!
//! Ideia central: medir o que a pessoa espera (ler as configurações, desenhar o modo
//! Fast, compilar do zero e de novo), cinco vezes cada, e dizer a mediana.
//! Entra: um `.tex`. Sai: uma tabela em Markdown, com a máquina e a versão.
use std::{fs, io, path::Path, process::Command, time::Instant};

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
    // A função grava exatamente cb bytes nesta estrutura do C, do tamanho certo.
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
    // O getrusage preenche a estrutura quando dá certo; o Darwin responde em bytes.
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
    // Deixa ativa a última linha, vazia, para a primeira poder ser um sumário.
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

fn command(program: &str, args: &[&str], dir: &Path) -> io::Result<()> {
    let output = Command::new(program).args(args).current_dir(dir).output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{program} failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )))
    }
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
                Command::new("sysctl")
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
    let engine = ["latexmk", "pdflatex"].into_iter().find(|engine| {
        Command::new(engine)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if let Some(engine) = engine {
        let mut full = [0.; 5];
        let mut incremental = [0.; 5];
        let name = path.file_name().unwrap().to_string_lossy();
        let stem = path.file_stem().unwrap().to_string_lossy();
        for index in 0..5 {
            let temp = tempfile::tempdir()?;
            copy_inputs(path.parent().unwrap(), temp.path())?;
            let build = || -> io::Result<()> {
                if engine == "latexmk" {
                    command(
                        engine,
                        &["-pdf", "-interaction=nonstopmode", "-halt-on-error", &name],
                        temp.path(),
                    )
                } else {
                    command(
                        engine,
                        &["-interaction=nonstopmode", "-halt-on-error", &name],
                        temp.path(),
                    )?;
                    if source.contains("\\bibliography{") {
                        command("bibtex", &[&stem], temp.path())?;
                    }
                    for _ in 0..2 {
                        command(
                            engine,
                            &["-interaction=nonstopmode", "-halt-on-error", &name],
                            temp.path(),
                        )?;
                    }
                    Ok(())
                }
            };
            let start = Instant::now();
            build()?;
            full[index] = start.elapsed().as_secs_f64() * 1000.;
            use std::io::Write;
            writeln!(
                fs::OpenOptions::new()
                    .append(true)
                    .open(temp.path().join(&*name))?,
                "% incremental benchmark {index}"
            )?;
            let start = Instant::now();
            build()?;
            incremental[index] = start.elapsed().as_secs_f64() * 1000.;
        }
        println!(
            "| Full build ({engine}) | {:.3} ms |\n| Incremental rebuild ({engine}) | {:.3} ms |",
            median(full),
            median(incremental)
        );
    } else {
        println!(
            "| Full build | TeX engine not found (skipped) |\n| Incremental rebuild | TeX engine not found (skipped) |"
        );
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
