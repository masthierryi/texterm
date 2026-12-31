//! Whether a search tells upper from lower case, and `á` from `a`.
//!
//! The idea: two options of the person, the same for the bar of find and for Ctrl+P, each
//! with a button in both. What does not count is removed from the two sides before
//! comparing. In: a text. Out: the text to compare, or the places where another one is.
use super::widgets;
use crate::{config::Config, i18n::tr};
use std::ops::Range;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exact {
    pub case: bool,
    pub accents: bool,
}

impl Exact {
    /// For the names of the program itself: nobody types them with care.
    pub const NOTHING: Self = Self {
        case: false,
        accents: false,
    };

    pub fn of(c: &Config) -> Self {
        Self {
            case: c.search_match_case,
            accents: c.search_match_accents,
        }
    }

    /// The letters of `c` that count.
    fn letters(self, c: char, mut add: impl FnMut(char)) {
        let mut lower = |c: char| match self.case {
            true => add(c),
            false => c.to_lowercase().for_each(&mut add),
        };
        if self.accents || c.is_ascii() {
            lower(c);
        } else {
            let base = c.nfd().filter(|c| !is_combining_mark(*c));
            base.for_each(&mut lower);
        }
    }

    pub fn fold(self, text: &str) -> String {
        let mut folded = String::new();
        // An accent typed apart is the same as the letter with it.
        for c in text.nfc() {
            self.letters(c, |c| folded.push(c));
        }
        folded
    }

    /// All the places of `query` in `text`, in characters.
    pub fn find_all(self, text: &ropey::Rope, query: &str) -> Vec<Range<usize>> {
        let mut wanted = Vec::new();
        for c in query.chars() {
            self.letters(c, |c| wanted.push(c));
        }
        let (mut letters, mut places) = (Vec::new(), Vec::new());
        for (at, c) in text.chars().enumerate() {
            self.letters(c, |c| {
                letters.push(c);
                places.push(at);
            });
        }
        let mut found = Vec::new();
        let mut at = 0;
        while !wanted.is_empty() && at + wanted.len() <= letters.len() {
            if letters[at..].starts_with(&wanted) {
                let last = places[at + wanted.len() - 1] + 1;
                // A loose accent belongs to the letter before it.
                let marks = text.chars_at(last).take_while(|c| is_combining_mark(*c));
                let end = last + if self.accents { 0 } else { marks.count() };
                found.push(places[at]..end);
                at += wanted.len();
            } else {
                at += 1;
            }
        }
        found
    }
}

/// The two buttons. True when one of them changed.
pub fn toggles(ui: &mut egui::Ui, c: &mut Config) -> bool {
    let mut is_changed = false;
    for (label, tip, is_on) in [
        ("Aa", tr("Match case"), c.search_match_case),
        ("Áá", tr("Match accents"), c.search_match_accents),
    ] {
        let button = widgets::choice_button(ui, c, label, is_on).on_hover_text(tip);
        if button.clicked() {
            match label {
                "Aa" => c.search_match_case = !is_on,
                _ => c.search_match_accents = !is_on,
            }
            is_changed = true;
        }
    }
    is_changed
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn case_and_accents_count_only_when_asked() {
    let text = ropey::Rope::from_str("diário 🙂 Diario DIÁRIO dia\u{301}rio");
    for (case, accents, query, expected) in [
        (true, true, "diário", vec![0..6]),
        (true, true, "dario", vec![]),
        (false, true, "diário", vec![0..6, 16..22]),
        (true, false, "diario", vec![0..6, 23..30]),
        (false, false, "diario", vec![0..6, 9..15, 16..22, 23..30]),
        (false, false, "DIÁRIO", vec![0..6, 9..15, 16..22, 23..30]),
        (false, false, "", vec![]),
    ] {
        let exact = Exact { case, accents };
        assert_eq!(exact.find_all(&text, query), expected, "{exact:?} {query}");
    }
    let exact = Exact {
        case: true,
        accents: true,
    };
    assert_eq!(exact.fold("Dia\u{301}rio"), "Diário");
    assert_eq!(Exact::NOTHING.fold("Introdução"), "introducao");
}
