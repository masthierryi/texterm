//! 'view' supplies the page, node and enclosing box, but silently substitutes
//! nearby lines and doesn't print the matched tag. Use a flat witness from
//! -synctex=-1 to require an actual space on that input line. No resolver,
//! inverse search, tree construction or fallback to source-text search.
use super::{Result, pdf::Page};
use egui::{Rect, pos2};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, Copy)]
pub(super) struct Stop {
    pub page: usize,
    baseline: f32,
    left: Option<f32>,
    right: f32,
}

pub(super) type Stops = BTreeMap<(PathBuf, usize), Vec<Stop>>;
const MAX_GAP_PT: f32 = 12.;

pub(super) fn witnesses(raw: &str, dir: &Path, root: &Path) -> Result<Stops> {
    const SP_PER_BP: f32 = 65536. * 72.27 / 72.;
    for field in ["Magnification:1000", "Unit:1", "X Offset:0", "Y Offset:0"] {
        if !raw.lines().any(|s| s == field) {
            return Err(format!("unsupported SyncTeX scale, expected {field}").into());
        }
    }
    let mut inputs = BTreeMap::new();
    let mut stops = Stops::new();
    let mut page = 0;
    let mut previous = None;
    let root = root.canonicalize()?;
    for line in raw.lines() {
        if let Some((tag, name)) = line.strip_prefix("Input:").and_then(|s| s.split_once(':')) {
            if name.ends_with(".tex")
                && let Ok(path) = dir.join(name).canonicalize()
                && let Ok(relative) = path.strip_prefix(&root)
            {
                inputs.insert(tag, relative.to_owned());
            }
        } else if let Some(number) = line.strip_prefix('{') {
            page = number.parse()?;
            previous = None;
        } else if line.starts_with(['(', ')', '[', ']', '}']) {
            previous = None;
        } else if let Some(node) = line.strip_prefix(['g', 'k', 'h']) {
            let Some((key, position)) = node.split_once(':') else {
                continue;
            };
            let Some((tag, n)) = key.split_once(',') else {
                continue;
            };
            let (xy, dimensions) = position.split_once(':').unwrap_or((position, "0"));
            let Some((x, y)) = xy.split_once(',') else {
                continue;
            };
            let x = x.parse::<f32>()? / SP_PER_BP;
            let y = y.parse::<f32>()? / SP_PER_BP;
            let width = dimensions.split(',').next().unwrap().parse::<f32>()? / SP_PER_BP;
            if line.starts_with('h') {
                // Empty paragraph indent advances the start, never labels a word.
                previous = Some((x + width, y));
                continue;
            }
            // Justified interword glue is recorded as a positive kern. Ignore
            // zero-width right skips and small intra-word font corrections.
            if line.starts_with('k') && width < 1. {
                continue;
            }
            let left = previous
                .filter(|&(_, baseline)| baseline == y)
                .map(|(x, _)| x);
            previous = Some((x, y));
            // A forced break can tag the previous row's entire right skip
            // with the next word's line. It cannot be an interword gap.
            if width > MAX_GAP_PT || left.is_some_and(|start| x <= start) {
                continue;
            }
            if let Some(path) = inputs.get(tag) {
                stops
                    .entry((path.clone(), n.parse()?))
                    .or_default()
                    .push(Stop {
                        page,
                        baseline: y,
                        left,
                        right: x,
                    });
            }
        }
    }
    Ok(stops)
}

// Do not join positions across lines or columns. CLI x may point to the end
// of the glyph run or an internal kern, while the tagged glue ends at right.
fn interval(stop: Stop, output: &str) -> Option<Rect> {
    let mut found = None;
    for record in output.split("Page:").skip(1) {
        let mut fields = record.lines();
        let page: usize = fields.next()?.trim().parse().ok()?;
        let values: BTreeMap<_, _> = fields.filter_map(|l| l.split_once(':')).collect();
        let point = |k: &str| values.get(k)?.trim().parse::<f32>().ok();
        let (x, y, h, v, w, height) = (
            point("x")?,
            point("y")?,
            point("h")?,
            point("v")?,
            point("W")?,
            point("H")?,
        );
        let left = stop.left.unwrap_or(h);
        if page != stop.page
            || (y - stop.baseline).abs() > 0.05
            || height <= 0.
            || left < h - 0.1
            || stop.right > h + w + 0.1
            || x < left - 0.5
            || x > stop.right + 0.5
        {
            continue;
        }
        let area = Rect::from_min_max(pos2(left, v - height), pos2(stop.right, v));
        if !area.is_finite() || !area.is_positive() || found.is_some() {
            return None;
        }
        found = Some(area);
    }
    found
}

pub(super) fn view(pdf: &Path, input: &Path, line: usize, stop: Stop) -> Result<Option<Rect>> {
    let result = Command::new("synctex")
        .current_dir(pdf.parent().unwrap())
        .env_remove("SYNCTEX_VIEWER")
        .args(["view", "-i"])
        .arg(format!("{line}:0:{}", input.display()).replace('\\', "/"))
        .arg("-o")
        .arg(pdf.file_name().unwrap())
        .output()?;
    if !result.status.success() {
        return Err(format!(
            "synctex view {}:{line} {}: {} {}",
            input.display(),
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(interval(stop, &String::from_utf8_lossy(&result.stdout)))
}

pub(super) fn project(page: &Page, area: Rect) -> Option<usize> {
    let mut best = 0.;
    let mut second = 0.;
    let mut index = None;
    for (i, (_, word)) in page.words.iter().enumerate() {
        let overlap = area.intersect(*word);
        if !overlap.is_positive() {
            continue;
        }
        let score = overlap.area() / (word.width() * word.height().min(area.height()));
        if score > best {
            second = best;
            best = score;
            index = Some(i);
        } else if score > second {
            second = score;
        }
    }
    let i = index?;
    // Require at least 75% coverage, a clear 20-point lead, and reject
    // intervals extending far beyond the winning word (e.g. column gutters).
    (best >= 0.75 && best - second > 0.20 && area.width() <= page.words[i].1.width() + MAX_GAP_PT)
        .then_some(i)
}

#[test]
fn ignore_indent_zero_kern_and_previous_rows_right_skip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("input.tex"), "")?;
    let raw = "Input:1:./input.tex\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\n\
        {1\nk1,8:31409438,8865054:19479280\n)\n\
        h1,8:8799518,9651486:983040,0,0\nk1,8:9782558,9651486:0\n\
        g1,8:11420558,9651486\nk1,9:12950137,9651486:145635\n";
    let stops = witnesses(raw, dir.path(), dir.path())?;
    let row = &stops[&(PathBuf::from("input.tex"), 8)];
    assert_eq!(row.len(), 1);
    assert!((row[0].left.unwrap() - 148.71).abs() < 0.01);
    assert_eq!(
        stops[&(PathBuf::from("input.tex"), 9)][0].left,
        Some(row[0].right)
    );
    Ok(())
}

#[test]
fn only_use_the_tagged_row_and_column() {
    let stop = Stop {
        page: 1,
        left: Some(12.),
        right: 30.,
        baseline: 42.,
    };
    let cli = "Page:1\nx:28\ny:42\nh:10\nv:44\nW:40\nH:9\n";
    assert!(interval(stop, cli).is_some());
    assert!(
        interval(
            Stop {
                right: 100.,
                ..stop
            },
            cli
        )
        .is_none()
    );
    assert!(
        interval(
            Stop {
                baseline: 43.,
                ..stop
            },
            cli
        )
        .is_none()
    );
    assert!(interval(Stop { page: 2, ..stop }, cli).is_none());
}
