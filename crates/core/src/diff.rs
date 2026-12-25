//! Compares two texts line by line, and merges three.
//!
//! The idea: what both have in common is found by the algorithm of Myers, with a budget;
//! past it, the stretch becomes a single replacement instead of making the window wait.
//! Everything is measured in lines with their ends, so that joining the pieces gives back
//! the same bytes. The merge of three only asks about the line that both sides changed.
//!
//! In: the old text, the new one and, in a conflict, the one from outside. Out: a
//! `DiffDocument` with the hunks, which the screen shows and Git or the disk apply.
use crate::line_endings::{LineEnding, fragment_lf};
use similar::{Algorithm, DiffTag, capture_diff_slices};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    ReadOnlySnapshot,
    TwoWayConflict,
    ThreeWayConflict,
    ModifyDelete,
    BinaryOrNonUtf8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Pending,
    KeepLocal,
    UseRemote,
    KeepBoth,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub context: String,
    pub base: Option<String>,
    pub left: String,
    pub right: String,
    // Ranges of lines from zero, without the end, in each version shown.
    pub old: Range<usize>,
    pub new: Range<usize>,
    pub resolution: Resolution,
}

impl DiffHunk {
    pub fn result(&self) -> Result<String, &'static str> {
        match &self.resolution {
            Resolution::Pending => Err("Resolve all pending hunks first."),
            Resolution::KeepLocal => Ok(self.left.clone()),
            Resolution::UseRemote => Ok(self.right.clone()),
            Resolution::KeepBoth => {
                let sep = if !self.left.is_empty()
                    && !self.left.ends_with('\n')
                    && !self.right.is_empty()
                {
                    "\n"
                } else {
                    ""
                };
                Ok(format!("{}{sep}{}", self.left, self.right))
            }
            Resolution::Custom(s) => Ok(fragment_lf(s).into_owned()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffDocument {
    pub relative_path: String,
    pub line_ending: LineEnding,
    pub mode: DiffMode,
    pub left_label: &'static str,
    pub right_label: String,
    pub hunks: Vec<DiffHunk>,
    pub tail: String,
    pub source_ref: String,
    pub non_textual_reason: Option<&'static str>,
    pub notice: Option<&'static str>,
    pub whole: Resolution,
    pub present: [bool; 2],
    pub binary: Option<[std::sync::Arc<[u8]>; 2]>,
    pub error: Option<&'static str>,
}

const COARSE: &str =
    "Large change · showing one coarse hunk. Review both versions before applying.";
const MALFORMED: &str =
    "Malformed or incomplete conflict markers. Repair the working file and reopen the comparison.";
fn lines(s: &str) -> Vec<&str> {
    s.split_inclusive('\n').collect()
}
fn len(s: &str) -> usize {
    s.split_inclusive('\n').count()
}
pub fn textual(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}
fn lf(bytes: &[u8]) -> String {
    fragment_lf(std::str::from_utf8(bytes).expect("validated text")).into_owned()
}

struct Edit {
    old: Range<usize>,
    new: Range<usize>,
}

// Cuts what is equal before counting the budget, also when there are only insertions and
// the product is zero.
fn edits(a: &[&str], b: &[&str]) -> (Vec<Edit>, bool) {
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let s = a[p..]
        .iter()
        .rev()
        .zip(b[p..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let x = p..a.len() - s;
    let y = p..b.len() - s;
    if x.len().max(y.len()) > 4000 || x.len().saturating_mul(y.len()) > 2_000_000 {
        return (vec![Edit { old: x, new: y }], true);
    }
    let shift = |r: Range<usize>| p + r.start..p + r.end;
    (
        capture_diff_slices(Algorithm::Myers, &a[x], &b[y])
            .into_iter()
            .filter(|op| op.tag() != DiffTag::Equal)
            .map(|op| Edit {
                old: shift(op.old_range()),
                new: shift(op.new_range()),
            })
            .collect(),
        false,
    )
}

impl DiffDocument {
    fn empty(
        path: &str,
        source: String,
        target: &[u8],
        mode: DiffMode,
        labels: [&'static str; 2],
    ) -> Self {
        Self {
            relative_path: path.into(),
            source_ref: source,
            line_ending: std::str::from_utf8(target)
                .ok()
                .and_then(LineEnding::detect)
                .unwrap_or(LineEnding::Lf),
            mode,
            left_label: labels[0],
            right_label: labels[1].into(),
            hunks: vec![],
            tail: String::new(),
            non_textual_reason: None,
            notice: None,
            error: None,
            whole: Resolution::Pending,
            present: [true, true],
            binary: None,
        }
    }

    fn check(&mut self, sides: [Option<&[u8]>; 2], extra: &[Option<&[u8]>], binary: bool) -> bool {
        if self.present != [true, true] {
            self.mode = DiffMode::ModifyDelete;
            self.non_textual_reason =
                Some("A version was deleted. Choose the whole file or confirm deletion.");
        } else if binary || sides.iter().chain(extra).flatten().any(|b| !textual(b)) {
            self.mode = DiffMode::BinaryOrNonUtf8;
            self.binary = Some(sides.map(|bytes| std::sync::Arc::from(bytes.unwrap_or_default())));
            self.non_textual_reason =
                Some("Binary or non-UTF-8 content. Text comparison is unavailable.");
        }
        self.non_textual_reason.is_none()
    }

    fn push(&mut self, left: String, right: String, base: Option<String>) {
        let n = len(&self.tail);
        let (a, b) = self
            .hunks
            .last()
            .map_or((n, n), |h| (h.old.end + n, h.new.end + n));
        self.hunks.push(DiffHunk {
            context: std::mem::take(&mut self.tail),
            base,
            old: a..a + len(&left),
            new: b..b + len(&right),
            left,
            right,
            resolution: Resolution::Pending,
        });
    }

    fn compare(&mut self, a: &str, b: &str) {
        let (a, b) = (lines(a), lines(b));
        let (changes, coarse) = edits(&a, &b);
        if coarse {
            self.notice = Some(COARSE);
        }
        let mut cursor = 0;
        for edit in changes {
            self.tail = a[cursor..edit.old.start].concat();
            cursor = edit.old.end;
            self.push(a[edit.old].concat(), b[edit.new].concat(), None);
        }
        self.tail = a[cursor..].concat();
    }

    pub fn history(path: &str, source: String, old: &[u8], current: &[u8]) -> Self {
        let mut doc = Self::empty(
            path,
            source,
            current,
            DiffMode::ReadOnlySnapshot,
            ["Snapshot", "Working tree"],
        );
        if doc.check([Some(old), Some(current)], &[], false) {
            doc.compare(&lf(old), &lf(current));
        }
        doc
    }

    pub fn session(
        path: &str,
        source: String,
        base: Option<&[u8]>,
        original: Option<&[u8]>,
        copy: Option<&[u8]>,
        binary: bool,
    ) -> Self {
        let mut doc = Self::empty(
            path,
            source,
            original.unwrap_or_default(),
            DiffMode::TwoWayConflict,
            ["Original on disk", "Session copy"],
        );
        doc.present = [original.is_some(), copy.is_some()];
        if doc.check([original, copy], &[base], binary) {
            let a = lf(original.unwrap());
            let b = lf(copy.unwrap());
            if let Some(base) = base {
                doc.mode = DiffMode::ThreeWayConflict;
                doc.align(&lf(base), &a, &b);
            } else {
                doc.compare(&a, &b);
            }
        }
        doc
    }

    /// A text someone suggests, already accepted in every part: what is left is to look.
    pub fn proposal(path: &str, source: String, now: &str, suggested: &str) -> Self {
        let (now, suggested) = (now.as_bytes(), suggested.as_bytes());
        let mut doc = Self::session(path, source, None, Some(now), Some(suggested), false);
        doc.left_label = "Current text";
        doc.right_label = "Suggestion".into();
        doc.select_all(Resolution::UseRemote);
        doc
    }

    /// The file as another program left it, against the unsaved text. What only one side
    /// changed comes already resolved.
    pub fn disk(path: &str, source: String, base: &str, disk: &[u8], mine: &str) -> Self {
        let mut doc = Self::session(
            path,
            source,
            Some(base.as_bytes()),
            Some(disk),
            Some(mine.as_bytes()),
            false,
        );
        doc.left_label = "Disk version";
        doc.right_label = "Editor version".into();
        for hunk in &mut doc.hunks {
            if hunk.base.as_ref() == Some(&hunk.left) {
                hunk.resolution = Resolution::UseRemote;
            }
        }
        doc
    }

    // Joins only the stretches of the base that touch. What changed only outside becomes
    // protected context, and not even Accept All takes it out of place.
    fn align(&mut self, base: &str, a: &str, b: &str) {
        if base == b || a == b {
            self.tail = a.into();
            return;
        }
        let (base, a, b) = (lines(base), lines(a), lines(b));
        let (ours, x) = edits(&base, &a);
        let (theirs, y) = edits(&base, &b);
        if x || y {
            self.notice = Some(COARSE);
            let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            let suffix = a[prefix..]
                .iter()
                .rev()
                .zip(b[prefix..].iter().rev())
                .take_while(|(x, y)| x == y)
                .count();
            self.tail = a[..prefix].concat();
            self.push(
                a[prefix..a.len() - suffix].concat(),
                b[prefix..b.len() - suffix].concat(),
                None,
            );
            self.tail = a[a.len() - suffix..].concat();
            return;
        }
        // Splits a replacement from outside, of one line by one, at the edges of what the
        // session edited. Without this, a neighbor line would be offered for replacement
        // without the session having touched it.
        let cuts: Vec<_> = theirs
            .iter()
            .flat_map(|e| [e.old.start, e.old.end])
            .collect();
        let mut changes: Vec<_> = ours
            .into_iter()
            .flat_map(|e| {
                if e.old.len() != e.new.len() {
                    return vec![e];
                }
                let mut pieces = Vec::new();
                let mut start = e.old.start;
                let first = cuts.partition_point(|&v| v <= start);
                for end in cuts[first..]
                    .iter()
                    .copied()
                    .take_while(|&v| v < e.old.end)
                    .chain([e.old.end])
                {
                    if end > start {
                        let shift = |v| e.new.start + (v - e.old.start);
                        pieces.push(Edit {
                            old: start..end,
                            new: shift(start)..shift(end),
                        });
                        start = end;
                    }
                }
                pieces
            })
            .map(|e| (e, 0))
            .chain(theirs.into_iter().map(|e| (e, 1)))
            .collect();
        changes.sort_by_key(|(e, _)| (e.old.start, e.old.end));
        let mut changes = changes.into_iter().peekable();
        let (mut pos, mut i, mut j) = (0, 0, 0);
        while let Some((first, side)) = changes.next() {
            let mut span = first.old;
            let common = span.start - pos;
            self.tail.push_str(&base[pos..span.start].concat());
            i += common;
            j += common;
            let mut delta = [0isize; 2];
            delta[side] = first.new.len() as isize - span.len() as isize;
            while changes
                .peek()
                .is_some_and(|(e, _)| e.old.start < span.end || e.old == span)
            {
                let (e, k) = changes.next().unwrap();
                delta[k] += e.new.len() as isize - e.old.len() as isize;
                span.end = span.end.max(e.old.end);
            }
            let u = i + span.len().checked_add_signed(delta[0]).unwrap();
            let v = j + span.len().checked_add_signed(delta[1]).unwrap();
            let left = a[i..u].concat();
            let right = b[j..v].concat();
            pos = span.end;
            let ancestor = base[span].concat();
            if left == right || right == ancestor {
                self.tail.push_str(&left);
            } else {
                self.push(left, right, Some(ancestor));
            }
            i = u;
            j = v;
        }
        self.tail.push_str(&base[pos..].concat());
    }

    pub fn conflict(path: &str, source: String, work: &[u8], stages: [Option<&[u8]>; 3]) -> Self {
        let [base, local, remote] = stages;
        let mut doc = Self::empty(
            path,
            source,
            work,
            DiffMode::TwoWayConflict,
            ["Local (HEAD)", "Remote (@{upstream})"],
        );
        if stages.iter().any(Option::is_some) {
            doc.present = [local.is_some(), remote.is_some()];
        }
        if !doc.check([local, remote], &[base, Some(work)], false) {
            return doc;
        }
        if base.is_some() {
            doc.mode = DiffMode::ThreeWayConflict;
        }
        let text = lf(work);
        if has_markers(&text) {
            if doc.parse(&text).is_err() {
                doc.hunks.clear();
                doc.tail = text;
                doc.error = Some(MALFORMED);
            } else if let [Some(base), Some(local), Some(remote)] = stages {
                doc.attach_base(&lf(base), &lf(local), &lf(remote));
            }
        } else if let (Some(a), Some(b)) = (local, remote) {
            doc.notice = Some(
                "No conflict markers. Review the complete index versions before replacing the working file.",
            );
            doc.push(lf(a), lf(b), base.map(lf));
        } else {
            doc.error = Some(MALFORMED);
        }
        doc
    }

    // The ordinary marks do not have the ancestor. They are only tied to the prepared
    // edits when there is no doubt; the context is never changed nor the conflict
    // enlarged.
    fn attach_base(&mut self, base: &str, local: &str, remote: &str) {
        if self.hunks.iter().all(|h| h.base.is_some()) {
            return;
        }
        let (base, local, remote) = (lines(base), lines(local), lines(remote));
        let (a, x) = edits(&base, &local);
        let (b, y) = edits(&base, &remote);
        if x || y {
            return;
        }
        let mut candidates = std::collections::HashMap::new();
        let mut right = b.into_iter().peekable();
        for e in a {
            while right.peek().is_some_and(|r| r.old.start < e.old.start) {
                right.next();
            }
            if let Some(r) = right.peek().filter(|r| r.old == e.old) {
                candidates
                    .entry((local[e.new].concat(), remote[r.new.clone()].concat()))
                    .and_modify(|v| *v = None)
                    .or_insert_with(|| Some(base[e.old].concat()));
            }
        }
        for h in &mut self.hunks {
            if h.base.is_none() {
                h.base = candidates
                    .remove(&(h.left.clone(), h.right.clone()))
                    .flatten();
            }
        }
    }

    fn parse(&mut self, text: &str) -> Result<(), ()> {
        enum Section {
            Outside,
            Local,
            Base,
            Remote,
        }
        use Section::*;
        let mut state = Outside;
        let (mut left, mut right, mut base) = (String::new(), String::new(), None::<String>);
        for line in text.split_inclusive('\n') {
            if let Some(symbol) = marker(line) {
                let rest = line.trim_end().trim_start_matches(symbol);
                if !rest.is_empty() && (symbol == '=' || !rest.starts_with(char::is_whitespace)) {
                    return Err(());
                }
            }
            match (&state, marker(line)) {
                (Outside, Some('<')) => state = Local,
                (Local, Some('|')) => {
                    state = Base;
                    base = Some(String::new());
                    self.mode = DiffMode::ThreeWayConflict;
                }
                (Local | Base, Some('=')) => state = Remote,
                (Remote, Some('>')) => {
                    self.push(
                        std::mem::take(&mut left),
                        std::mem::take(&mut right),
                        base.take(),
                    );
                    state = Outside;
                }
                (_, Some(_)) => return Err(()),
                (Outside, None) => self.tail.push_str(line),
                (Local, None) => left.push_str(line),
                (Base, None) => base.as_mut().unwrap().push_str(line),
                (Remote, None) => right.push_str(line),
            }
        }
        if matches!(state, Outside) {
            Ok(())
        } else {
            Err(())
        }
    }

    pub fn select_all(&mut self, choice: Resolution) {
        if self.non_textual_reason.is_some() {
            self.whole = choice.clone();
        }
        for h in &mut self.hunks {
            h.resolution = choice.clone();
        }
    }
    pub fn conflict_stats(&self) -> String {
        match self.mode {
            DiffMode::BinaryOrNonUtf8 => "Binary".into(),
            DiffMode::ModifyDelete => "Modify/Delete".into(),
            _ if self.error.is_some() => "Invalid markers".into(),
            _ => {
                let h = self.hunks.len();
                format!("{h} hunks · {}/{h} resolved", h - self.pending())
            }
        }
    }

    pub fn pending(&self) -> usize {
        if self.non_textual_reason.is_some() {
            return usize::from(self.whole == Resolution::Pending);
        }
        self.hunks
            .iter()
            .filter(|h| h.resolution == Resolution::Pending)
            .count()
    }

    pub fn resolve(&self) -> Result<String, &'static str> {
        self.reconstruct(None)
    }
    pub fn restore_hunk(&self, index: usize) -> Result<String, &'static str> {
        if self.mode != DiffMode::ReadOnlySnapshot || index >= self.hunks.len() {
            return Err("Invalid snapshot hunk.");
        }
        self.reconstruct(Some(index))
    }
    fn reconstruct(&self, restore: Option<usize>) -> Result<String, &'static str> {
        if let Some(reason) = self.error.or(self.non_textual_reason) {
            return Err(reason);
        }
        let mut out = String::new();
        for (i, h) in self.hunks.iter().enumerate() {
            if !h.context.is_empty() && !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&h.context);
            if let Some(index) = restore {
                out.push_str(if i == index { &h.left } else { &h.right });
            } else {
                let piece = h.result()?;
                if !piece.is_empty() && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&piece);
            }
        }
        if !self.tail.is_empty() && !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&self.tail);
        if out.contains('\0') || (restore.is_none() && has_markers(&out)) {
            return Err("Remove conflict markers or NUL characters before applying.");
        }
        Ok(self.line_ending.render(&out).into_owned())
    }
}

pub fn has_markers(text: &str) -> bool {
    text.lines().any(|l| marker(l).is_some())
}

fn marker(line: &str) -> Option<char> {
    let line = line.trim_end_matches('\n');
    ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
        .into_iter()
        .find(|m| line.starts_with(m))
        .and_then(|m| m.chars().next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resolution::*;
    #[test]
    fn disk_changes_merge_with_unsaved_text() {
        let base = "um\ndois\ntrês\nquatro\ncinco\n";
        let disk = "UM\ndois\ntrês\nquatro 🎨\ncinco\n";
        let mine = "um\ndois\ntrês ç\nquatro ã\ncinco\nseis\n";
        let mut doc = DiffDocument::disk("a.tex", "x".into(), base, disk.as_bytes(), mine);
        // Only the line both changed waits for an answer.
        assert_eq!(doc.pending(), 1);
        for hunk in &mut doc.hunks {
            if hunk.resolution == Resolution::Pending {
                hunk.resolution = Resolution::KeepLocal;
            }
        }
        let merged = doc.resolve().unwrap();
        assert!(
            merged.starts_with("UM\ndois\n") && merged.ends_with("cinco\nseis\n"),
            "{merged}"
        );
        assert!(merged.contains("quatro 🎨"));
    }

    #[test]
    fn side_labels_follow_source_even_for_binary_files() {
        let data = b"\0";
        let history = DiffDocument::history("f", String::new(), data, data);
        assert_eq!(
            (history.left_label, history.right_label.as_str()),
            ("Snapshot", "Working tree")
        );
        let session = DiffDocument::session("f", String::new(), None, Some(data), Some(data), true);
        assert_eq!(
            (session.left_label, session.right_label.as_str()),
            ("Original on disk", "Session copy")
        );
        let git = DiffDocument::conflict("f", String::new(), data, [None; 3]);
        assert_eq!(
            (git.left_label, git.right_label.as_str()),
            ("Local (HEAD)", "Remote (@{upstream})")
        );
    }

    #[test]
    fn adjacent_edits_context_and_pending() {
        let old = "ç ã é 🦀\nA\nB\nsame\nlast";
        let mut d = DiffDocument::history("f", "1".into(), old.as_bytes(), old.as_bytes());
        assert!(d.hunks.is_empty());
        assert_eq!(d.resolve().unwrap(), old);
        d = DiffDocument::history(
            "f",
            "1".into(),
            old.as_bytes(),
            "ç ã é 🦀\nX\nY\nsame\nnew\n".as_bytes(),
        );
        assert_eq!(d.hunks.len(), 2);
        assert_eq!(d.hunks[0].old, 1..3);
        d.hunks[0].resolution = KeepLocal;
        assert!(d.resolve().is_err());
        assert_eq!(d.restore_hunk(0).unwrap(), "ç ã é 🦀\nA\nB\nsame\nnew\n");
        d.hunks[1].resolution = KeepBoth;
        assert_eq!(d.resolve().unwrap(), format!("{old}\nnew\n"));
    }
    #[test]
    fn marker_formats_and_endings() {
        for eol in ["\n", "\r\n"] {
            for base in ["", "||||||| ancestor\nnever\n"] {
                let raw = format!(
                    "merged\n<<<<<<< HEAD\nç ã é 🦀\n{base}=======\nother\n>>>>>>> branch\nend"
                )
                .replace('\n', eol);
                let mut d = DiffDocument::conflict("file", "ref".into(), raw.as_bytes(), [None; 3]);
                assert_eq!(
                    d.hunks[0].base.as_deref(),
                    (!base.is_empty()).then_some("never\n")
                );
                for (r, result) in [
                    (KeepLocal, "ç ã é 🦀\n"),
                    (UseRemote, "other\n"),
                    (KeepBoth, "ç ã é 🦀\nother\n"),
                    (Custom("manual\r\n".into()), "manual\n"),
                ] {
                    d.select_all(r);
                    assert_eq!(
                        d.resolve().unwrap(),
                        format!("merged\n{result}end").replace('\n', eol)
                    );
                }
                d.select_all(Custom("<<<<<<< bad\n".into()));
                assert!(d.resolve().is_err());
            }
        }
    }
    #[test]
    fn malformed_and_binary_are_not_rewritten() {
        for input in [
            "a\n=======\nb",
            ">>>>>>>\n",
            "<<<<<<<\na\n|||||||\nb\n>>>>>>>",
            "<<<<<<<\na\n=======\nb",
            "<<<<<<<\n<<<<<<<\n=======\n>>>>>>>",
        ] {
            let mut d = DiffDocument::conflict("f", "s".into(), input.as_bytes(), [None; 3]);
            d.select_all(KeepLocal);
            assert_eq!(d.tail, input);
            assert!(d.resolve().is_err());
        }
        for b in [b"\0".as_slice(), b"\xff"] {
            let d = DiffDocument::history("f", "s".into(), b, b"");
            assert_eq!(d.mode, DiffMode::BinaryOrNonUtf8);
            assert!(d.hunks.is_empty() && d.resolve().is_err());
        }
    }
    #[test]
    fn caps_after_trimming() {
        for (a, b) in [(5000, 0), (1500, 1500)] {
            let mut d = DiffDocument::history(
                "x",
                "s".into(),
                "a\n".repeat(a).as_bytes(),
                "b\n".repeat(b).as_bytes(),
            );
            assert_eq!(d.hunks.len(), 1);
            assert!(d.notice.is_some());
            d.select_all(KeepLocal);
            assert_eq!(d.resolve().unwrap(), "a\n".repeat(a));
        }
    }
    #[test]
    fn adjacent_external_edit_survives_custom_and_bulk_choices() {
        let mut doc = DiffDocument::session(
            "sub/main.tex",
            "s".into(),
            Some(b"a\nb\nc\n"),
            Some(b"ext\nlocal\nc\n"),
            Some(b"a\nremote\nc\n"),
            false,
        );
        assert_eq!(doc.hunks.len(), 1);
        doc.select_all(UseRemote);
        assert_eq!(doc.resolve().unwrap(), "ext\nremote\nc\n");
        doc.select_all(Custom("ç ã é 🦀".into()));
        assert_eq!(doc.resolve().unwrap(), "ext\nç ã é 🦀\nc\n");
    }

    #[test]
    fn skeleton_keeps_clean_merges_and_matches_stage_base() {
        let mut doc = DiffDocument::conflict(
            "file",
            "s".into(),
            b"clean merged\n<<<<<<< HEAD\nlocal\n=======\nremote\n>>>>>>> branch\nend\n",
            [
                Some(b"start\nbase\nend\n"),
                Some(b"start\nlocal\nend\n"),
                Some(b"start\nremote\nend\n"),
            ],
        );
        assert_eq!(doc.hunks[0].base.as_deref(), Some("base\n"));
        doc.select_all(UseRemote);
        assert_eq!(doc.resolve().unwrap(), "clean merged\nremote\nend\n");
    }

    #[test]
    fn three_way_preserves_external_context() {
        let mut d = DiffDocument::session(
            "x",
            "s".into(),
            Some(b"a\nb\nc\n"),
            Some(b"ext\r\na\r\nlocal\r\nc\r\n"),
            Some(b"a\nremote\nc\nnew"),
            false,
        );
        assert_eq!(d.hunks[0].base.as_deref(), Some("b\n"));
        d.select_all(UseRemote);
        assert_eq!(d.resolve().unwrap(), "ext\r\na\r\nremote\r\nc\r\nnew");
    }
}
