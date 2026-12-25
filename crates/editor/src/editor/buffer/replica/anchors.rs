//! Ties cursors and snippet stops to the text, and not to a number.
//!
//! When somebody else writes before your cursor, it has to move. The idea: it keeps which
//! character it is beside of, and Yrs says where that character went; if it was deleted,
//! the last known position answers. In: positions. Out: the same, after the edits of the
//! others.
use super::{DocumentBuffer, FileDoc, Positions, Tabstops};
use std::ops::Range;
use yrs::{Assoc, IndexedSequence, StickyIndex, Transact};

impl FileDoc {
    pub fn cursor_anchor(&self, scalar: usize) -> Option<StickyIndex> {
        let byte = self.lf.try_char_to_byte(scalar).ok()?;
        self.text
            .sticky_index(&self.doc.transact(), byte.try_into().ok()?, Assoc::After)
    }

    pub fn cursor_scalar(&self, anchor: &StickyIndex) -> Option<usize> {
        let byte = anchor.get_offset(&self.doc.transact())?.index as usize;
        let i = self.lf.try_byte_to_char(byte).ok()?;
        (self.lf.char_to_byte(i) == byte).then_some(i)
    }
}

// A deleted item may still lead to the gap where it was. Also keeps the stretch from
// before the edit, to tell that gap from a live field.
struct Field {
    bytes: Range<usize>,
    start: StickyIndex,
    end: StickyIndex,
}

pub(super) struct Anchors {
    pub(super) positions: Option<Positions>,
    selection: Option<Field>,
    reversed: bool,
    fields: Vec<Option<Field>>,
}

impl Anchors {
    pub(super) fn capture(b: &DocumentBuffer, file: &FileDoc, stops: Option<&Tabstops>) -> Self {
        let map = b.positions();
        let txn = file.doc.transact();
        let byte = |pos| Some(file.lf.char_to_byte(map.source(pos)?));
        let field = |range: &Range<usize>| {
            let bytes = byte(range.start)?..byte(range.end)?;
            // The tie to the right follows the next character. An empty stop moves past
            // what others insert in the same gap, also at the end of the file.
            let start = file
                .text
                .sticky_index(&txn, bytes.start.try_into().ok()?, Assoc::After)?;
            let end = if bytes.is_empty() {
                start.clone()
            } else {
                file.text
                    .sticky_index(&txn, bytes.end.try_into().ok()?, Assoc::Before)?
            };
            Some(Field { bytes, start, end })
        };
        Self {
            selection: field(&b.selected()),
            reversed: b.selection.is_some_and(|s| s > b.cursor),
            fields: stops
                .into_iter()
                .flat_map(Tabstops::ranges)
                .map(field)
                .collect(),
            positions: Some(map),
        }
    }

    pub(super) fn deleted(&mut self, removed: &Range<usize>) {
        if removed.is_empty() {
            return;
        }
        for field in &mut self.fields {
            if let Some(f) = field
                && removed.contains(&f.bytes.start)
                && f.bytes.end <= removed.end
            {
                *field = None;
            }
        }
    }

    pub(super) fn restore(self, b: &mut DocumentBuffer, stops: &mut Option<Tabstops>) {
        let map = b.positions();
        let file = b.file_doc().unwrap();
        let txn = file.doc.transact();
        let resolve = |field: Field| {
            let offset = |pos: StickyIndex| {
                let byte = pos.get_offset(&txn)?.index as usize;
                map.editor(file.lf.try_byte_to_char(byte).ok()?)
            };
            let start = offset(field.start)?;
            let end = offset(field.end)?;
            (start <= end && (field.bytes.is_empty() || start < end)).then_some(start..end)
        };
        let selected = self.selection.and_then(resolve);
        let mut fields = self.fields.into_iter();
        if let Some(active) = stops
            && !active.rebase(b.len(), || fields.next().flatten().and_then(resolve))
        {
            *stops = None;
        }
        drop(txn);
        if let Some(range) = selected {
            let (anchor, cursor) = if self.reversed {
                (range.end, range.start)
            } else {
                (range.start, range.end)
            };
            b.cursor = cursor;
            b.selection = (anchor != cursor).then_some(anchor);
        }
    }
}
