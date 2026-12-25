//! Takes a position from one version of the text to another.
//!
//! The PDF is from a few seconds ago; the text already moved. The idea: the two versions
//! are compared and the position follows the stretch it is in. A word that does not exist
//! on the other side has no pair, and that is said; an equal one is never looked for.
//! Lines count from zero and positions are in characters, with `\n`.
//!
//! In: the two versions and a place. Out: the place in the other, or nothing.
use crate::files::sha256_hex;
use crate::line_endings::normalize_source_lf;
use ropey::Rope;
use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices};
use std::ops::Range;

#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub text: String,
    sha256: String,
}

/// A sequence number is valid inside the session of who hosts. The copies stay tied to
/// the exact build, even if edits arrive between the two downloads.
#[derive(Clone, Copy, Default)]
pub struct GuestRevision {
    pub build_version: u64,
    pub source_snapshot_seq: u64,
}
impl GuestRevision {
    pub fn stale(self, latest: u64, local_changed: bool) -> bool {
        self.build_version != 0 && (local_changed || latest > self.source_snapshot_seq)
    }
}

impl Snapshot {
    pub fn new(raw: &str) -> Self {
        let text = normalize_source_lf(raw).0;
        Self {
            sha256: sha256_hex(text.as_bytes()),
            text,
        }
    }

    pub fn differs(&self, live: &Rope) -> bool {
        self.sha256 != sha256_hex(normalize_source_lf(&live.to_string()).0.as_bytes())
    }
    pub fn compare(&self, live: &Rope) -> Remap {
        let text = normalize_source_lf(&live.to_string()).0;
        let is_stale = self.sha256 != sha256_hex(text.as_bytes());
        let mut edits = Vec::new();
        if is_stale {
            let old: Vec<_> = self.text.split_inclusive('\n').collect();
            let new: Vec<_> = text.split_inclusive('\n').collect();
            let a = offsets(&old);
            let b = offsets(&new);
            for op in capture_diff_slices(Algorithm::Myers, &old, &new) {
                if op.tag() == DiffTag::Equal {
                    continue;
                }
                let x = op.old_range();
                let y = op.new_range();
                if x.is_empty() || y.is_empty() {
                    edits.push([a[x.start]..a[x.end], b[y.start]..b[y.end]]);
                    continue;
                }
                let left = tokens(&old[x.clone()]);
                let right = tokens(&new[y.clone()]);
                let l = offsets(&left);
                let r = offsets(&right);
                for change in capture_diff_slices(Algorithm::Myers, &left, &right) {
                    if change.tag() == DiffTag::Equal {
                        continue;
                    }
                    let i = change.old_range();
                    let j = change.new_range();
                    edits.push([
                        a[x.start] + l[i.start]..a[x.start] + l[i.end],
                        b[y.start] + r[j.start]..b[y.start] + r[j.end],
                    ]);
                }
            }
        }
        Remap {
            is_stale,
            edits,
            lines: [starts(&self.text), starts(&text)],
        }
    }
}

fn starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            text.chars()
                .enumerate()
                .filter_map(|(i, c)| (c == '\n').then_some(i + 1)),
        )
        .collect()
}

fn offsets(parts: &[&str]) -> Vec<usize> {
    let mut n = 0;
    std::iter::once(0)
        .chain(parts.iter().map(|s| {
            n += s.chars().count();
            n
        }))
        .collect()
}

fn tokens<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    static TOKEN: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)\w+|[ \t]+|.").unwrap());
    lines
        .iter()
        .flat_map(|line| TOKEN.find_iter(line).map(|m| m.as_str()))
        .collect()
}

pub struct Remap {
    pub is_stale: bool,
    edits: Vec<[Range<usize>; 2]>,
    lines: [Vec<usize>; 2],
}

#[derive(Debug)]
pub struct Mapped {
    pub line: usize,
    pub chars: Range<usize>,
    pub confidence: f32,
}

impl Remap {
    pub fn to_live(&self, chars: Range<usize>) -> Mapped {
        self.translate(0, chars)
    }
    pub fn to_snapshot(&self, chars: Range<usize>) -> Mapped {
        self.translate(1, chars)
    }

    fn translate(&self, from: usize, span: Range<usize>) -> Mapped {
        // At the beginning, it holds on to the right; at the end, which is not included,
        // to the left. An inserted word has no pair, and another copy of it is never
        // looked for.
        let boundary = |pos: usize, end: bool| {
            let count = self.edits.partition_point(|pair| {
                let a = &pair[from];
                a.end < pos || (a.end == pos && (!a.is_empty() || !end))
            });
            if let Some(pair) = self.edits.get(count)
                && pair[from].contains(&pos)
            {
                let b = &pair[1 - from];
                return if end && pos > pair[from].start {
                    b.end
                } else {
                    b.start
                };
            }
            if count == 0 {
                pos
            } else {
                let prev = &self.edits[count - 1];
                prev[1 - from].end + (pos - prev[from].end)
            }
        };
        let start = boundary(span.start, false);
        let end = if span.is_empty() {
            start
        } else {
            boundary(span.end, true).max(start)
        };
        let line = self.lines[1 - from].partition_point(|&s| s <= start) - 1;
        let mut distance = 0;
        let mut lost = false;
        let region = span.start.saturating_sub(24)..span.end.saturating_add(24);
        for pair in &self.edits {
            let a = &pair[from];
            if a.start >= region.end {
                break;
            }
            if a.end <= region.start {
                continue;
            }
            let overlap = a
                .end
                .min(region.end)
                .saturating_sub(a.start.max(region.start));
            distance += overlap.max(pair[1 - from].len().min(region.len()));
            lost |= a.contains(&span.start) && pair[1 - from].is_empty();
        }
        let confidence = if lost || (!span.is_empty() && start == end) {
            0.
        } else {
            1. / (1. + distance as f32 / region.len() as f32)
        };
        Mapped {
            line,
            chars: start..end,
            confidence,
        }
    }
}

#[test]
fn guest_revision_remaps_after_download() {
    let revision = GuestRevision {
        build_version: 2,
        source_snapshot_seq: 8,
    };
    let remap = Snapshot::new("ç ã é 🙂").compare(&Rope::from_str("new\nç ã é 🙂"));
    assert!(!revision.stale(8, false));
    assert!(revision.stale(9, false) && revision.stale(8, remap.is_stale));
    assert_eq!(remap.to_live(0..7).chars, 4..11);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_word_tracks_eight_and_forty_minus_fifteen_both_ways() {
        let lines: String = (0..18).map(|i| format!("linha {i}\n")).collect();
        let before = format!("{lines}ç ã é 🙂 convergencia\noutra convergencia\n");
        let snapshot = Snapshot::new(&before);
        let start = lines.chars().count() + 8;
        for (insert, remove) in [(8, 0), (40, 15)] {
            let keep: String = lines.split_inclusive('\n').skip(remove).collect();
            let live = format!(
                "{}{keep}ç ã é 🙂 agora convergencia\noutra convergencia\n",
                "% convergencia\n".repeat(insert)
            );
            let rope = Rope::from_str(&live);
            let diff = snapshot.compare(&rope);
            let hit = diff.to_live(start..start + 12);
            assert_eq!(hit.line, 18 + insert - remove);
            assert_eq!(rope.slice(hit.chars.clone()), "convergencia");
            assert!(diff.is_stale && hit.confidence < 1.);
            let back = diff.to_snapshot(hit.chars);
            assert_eq!(back.line, 18);
            assert_eq!(back.chars, start..start + 12);
        }
    }

    #[test]
    fn normalized_identity_local_distance_and_deleted_word() {
        let s = Snapshot::new("\u{feff}ç ã é 🙂\r\nalvo aqui\nalvo");
        assert!(
            !s.compare(&Rope::from_str("ç ã é 🙂\nalvo aqui\nalvo"))
                .is_stale
        );
        let score = |text| s.compare(&Rope::from_str(text)).to_live(8..12).confidence;
        assert!(
            score("ç ã é 🙂\nx alvo aqui\nalvo") > score("ç ã é 🙂\nmais palavras alvo aqui\nalvo")
        );
        assert_eq!(score("ç ã é 🙂\naqui\nalvo"), 0.);
    }
}
