//! Resolve Vim word boundaries and logical columns to rope character positions.
//! Words stop at punctuation, whitespace and empty logical lines.
//! All inputs and outputs use character positions, including on CRLF lines.
use super::DocumentBuffer;

pub(super) fn last(b: &DocumentBuffer) -> usize {
    b.line_end(b.line())
        .saturating_sub(1)
        .max(b.line_range(b.line()).start)
}

pub(super) fn word_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

// An empty line counts as a word for w and b, but not for e.
pub(super) fn word_forward(b: &DocumentBuffer, mut i: usize) -> usize {
    let r = b.rope();
    let Some(c) = r.get_char(i) else { return i };
    let class = word_class(c);
    i += 1;
    if class != 0 {
        while r.get_char(i).is_some_and(|c| word_class(c) == class) {
            i += 1;
        }
    }
    while r.get_char(i).is_some_and(char::is_whitespace) {
        if r.char(i - 1) == '\n' && matches!(r.char(i), '\r' | '\n') {
            break;
        }
        i += 1;
    }
    i
}

pub(super) fn word_backward(b: &DocumentBuffer, mut i: usize) -> usize {
    let r = b.rope();
    while i > 0 && r.char(i - 1).is_whitespace() {
        i -= 1;
        if matches!(r.char(i), '\r' | '\n') && (i == 0 || r.char(i - 1) == '\n') {
            return i;
        }
    }
    if i > 0 {
        let class = word_class(r.char(i - 1));
        while i > 0 && word_class(r.char(i - 1)) == class {
            i -= 1;
        }
    }
    i
}

pub(super) fn word_end(b: &DocumentBuffer, index: usize) -> usize {
    let r = b.rope();
    let mut i = (index + 1).min(b.len());
    while r.get_char(i).is_some_and(char::is_whitespace) {
        i += 1;
    }
    if let Some(c) = r.get_char(i) {
        let class = word_class(c);
        while r.get_char(i + 1).is_some_and(|c| word_class(c) == class) {
            i += 1;
        }
    }
    i
}
