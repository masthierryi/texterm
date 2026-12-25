//! The bar of find and replace, above the text.
//!
//! The idea: the occurrences are found once for each text and each search and stay in a
//! list; walking between them and painting the visible ones is reading the list.
//! Replacing all is a single edit. In: what is searched, with or without a regular
//! expression. Out: the selection.
use super::widgets;
use crate::{config::Config, editor::buffer::DocumentBuffer, i18n::Strings};
use egui::{Id, Key, Modifiers, Ui};
use std::ops::Range;

#[derive(Default)]
pub struct Find {
    query: String,
    replacement: String,
    focused: bool,
    starts_replacing: bool,
    /// All the places where the text was found, in characters.
    matches: Vec<Range<usize>>,
    searched: Option<(ropey::Rope, String)>,
}

/// Lower case also finds upper case. An upper case letter makes the search exact.
fn find_all(text: &ropey::Rope, query: &str) -> Vec<Range<usize>> {
    let is_exact = query.chars().any(char::is_uppercase);
    let fold = |c: char| match is_exact {
        true => c,
        false => c.to_lowercase().next().unwrap_or(c),
    };
    let query: Vec<char> = query.chars().map(fold).collect();
    let text: Vec<char> = text.chars().map(fold).collect();
    let mut found = Vec::new();
    let mut at = 0;
    while !query.is_empty() && at + query.len() <= text.len() {
        if text[at..].starts_with(&query) {
            found.push(at..at + query.len());
            at += query.len();
        } else {
            at += 1;
        }
    }
    found
}

impl Find {
    /// Walks to the next place without opening the bar.
    pub fn step(&mut self, b: &mut DocumentBuffer, back: bool) -> bool {
        self.search(b);
        let from = if back {
            b.selected().start
        } else {
            b.selected().end
        };
        !self.query.is_empty() && self.go(b, from, back)
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Goes on with a search that had already been closed.
    pub fn again(query: &str) -> Self {
        Self {
            query: query.into(),
            ..Default::default()
        }
    }

    /// Puts the cursor in the replace field, when there is already something to search.
    pub fn replacing(mut self) -> Self {
        self.starts_replacing = !self.query.is_empty();
        self
    }

    /// Starts with what is selected, when it is part of a line.
    pub fn open(buffer: &DocumentBuffer) -> Self {
        let selected = buffer.rope().slice(buffer.selected()).to_string();
        let is_short = selected.chars().count() < 200 && !selected.contains('\n');
        Self {
            query: if is_short { selected } else { String::new() },
            ..Default::default()
        }
    }

    pub fn had_focus(ctx: &egui::Context) -> bool {
        ctx.memory(|m| {
            m.had_focus_last_frame(Id::new("find_query"))
                || m.had_focus_last_frame(Id::new("find_replacement"))
        })
    }

    /// The places inside a stretch, to be painted.
    pub fn matches_in(&self, window: Range<usize>) -> &[Range<usize>] {
        let first = self.matches.partition_point(|m| m.end <= window.start);
        let last = self.matches.partition_point(|m| m.start < window.end);
        &self.matches[first..last.max(first)]
    }

    fn search(&mut self, b: &DocumentBuffer) {
        let is_known = self
            .searched
            .as_ref()
            .is_some_and(|(text, query)| text.is_instance(b.rope()) && *query == self.query);
        if !is_known {
            self.matches = find_all(b.rope(), &self.query);
            self.searched = Some((b.rope().clone(), self.query.clone()));
        }
    }

    /// Selects the next place from a position on, going around at the end.
    fn go(&self, b: &mut DocumentBuffer, from: usize, back: bool) -> bool {
        let next = if back {
            self.matches.iter().rev().find(|m| m.end <= from)
        } else {
            self.matches.iter().find(|m| m.start >= from)
        };
        let around = if back {
            self.matches.last()
        } else {
            self.matches.first()
        };
        let Some(place) = next.or(around) else {
            b.selection = None;
            return false;
        };
        b.move_to(place.start, false);
        b.move_to(place.end, true);
        true
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        b: &mut DocumentBuffer,
        s: &Strings,
        reveal: &mut bool,
        c: &Config,
    ) -> bool {
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            let query = ui.add(
                widgets::field(ui, &mut self.query)
                    .id(Id::new("find_query"))
                    .hint_text(&s.find)
                    .desired_width(160.),
            );
            if !self.focused && !self.starts_replacing {
                query.request_focus();
                self.focused = true;
            }
            self.search(b);
            let current = self.matches.iter().position(|m| *m == b.selected());
            let count = match (self.query.is_empty(), current) {
                (true, _) => String::new(),
                (false, None) => self.matches.len().to_string(),
                (false, Some(i)) => format!("{} / {}", i + 1, self.matches.len()),
            };
            ui.add_sized([48., 18.], egui::Label::new(count).selectable(false));
            let enter = query.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let is_back = ui.input(|i| i.modifiers.contains(Modifiers::SHIFT));
            let previous = widgets::tool_text(ui, c, "Previous").clicked() || enter && is_back;
            let next = widgets::tool_text(ui, c, &s.next_match).clicked() || enter && !is_back;
            let replacement = ui.add(
                widgets::field(ui, &mut self.replacement)
                    .id(Id::new("find_replacement"))
                    .hint_text(&s.replace)
                    .desired_width(160.),
            );
            if std::mem::take(&mut self.starts_replacing) {
                replacement.request_focus();
                self.focused = true;
            }
            let replace = widgets::tool_text(ui, c, &s.replace).clicked();
            let all = widgets::tool_text(ui, c, &s.replace_all).clicked();
            close = widgets::tool_text(ui, c, &s.close).clicked();
            if self.query.is_empty() {
                return;
            }
            if all {
                let mut text = String::new();
                let mut from = 0;
                for place in &self.matches {
                    text.extend(b.rope().slice(from..place.start).chunks());
                    text.push_str(&self.replacement);
                    from = place.end;
                }
                text.extend(b.rope().slice(from..).chunks());
                if !self.matches.is_empty() {
                    b.replace(0..b.len(), &text);
                }
                *reveal = true;
            } else if previous || next || replace || query.changed() {
                if replace && current.is_some() {
                    b.replace(b.selected(), &self.replacement);
                    self.search(b);
                }
                let from = if previous || query.changed() {
                    // While typing, the search stays where it started.
                    b.selected().start
                } else {
                    b.selected().end
                };
                *reveal |= self.go(b, from, previous);
                if !query.has_focus() {
                    query.request_focus();
                }
            }
        });
        close
    }
}

#[test]
fn finds_in_both_directions_whatever_the_case() {
    use crate::editor::buffer::BufferKind;
    let text = "Ação 🙂 ação\nAÇÃO acao";
    let mut buffer = DocumentBuffer::new(None, BufferKind::Document, text);
    let mut find = Find {
        query: "ação".into(),
        ..Default::default()
    };
    find.search(&buffer);
    assert_eq!(find.matches, [0..4, 7..11, 12..16]);
    let near = find.matches_in(5..12);
    assert_eq!((near.len(), near.first()), (1, Some(&(7..11))));
    assert!(find.go(&mut buffer, 4, false));
    assert_eq!(buffer.selected(), 7..11);
    assert!(find.go(&mut buffer, 0, true));
    assert_eq!(buffer.selected(), 12..16);
    find.query = "Ação".into();
    find.search(&buffer);
    assert_eq!((find.matches.len(), find.matches[0].clone()), (1, 0..4));
    assert_eq!(Find::open(&buffer).query, "AÇÃO");
}
