//! Ties the keys to the snippets.
//!
//! The idea: Tab expands, moves along the stops or indents the text, in this order, and
//! one event of the system may bring several letters: each is treated alone, so that a
//! snippet that opens in the middle works. In: the key. Out: whether it was used.
use super::{
    buffer::DocumentBuffer,
    keymap::{KeyHandler, Outcome},
};
use crate::modules::Module;
pub use crate::snippets::engine::Tabstops;
use crate::{config::Config, format::Format, snippets::store::SnippetStore};
use egui::Event;

// A text event of the system may bring several keys, including the one that takes Vim to
// insertion. Only what the person typed goes through the triggers.
pub fn handle(
    handler: &mut dyn KeyHandler,
    event: &Event,
    b: &mut DocumentBuffer,
    c: &Config,
    store: &SnippetStore,
    session: &mut Option<Tabstops>,
) -> Outcome {
    if b.format() == Format::Plain || (!c.has(Module::Snippets) && session.is_none()) {
        return handler.handle(event, b, c);
    }
    if let Event::Text(text) | Event::Ime(egui::ImeEvent::Commit(text)) = event
        && text.chars().nth(1).is_some()
        && c.has(Module::Snippets)
    {
        let mut outcome = Outcome::Handled;
        for ch in text.chars() {
            let next = if matches!(event, Event::Text(_)) {
                Event::Text(ch.to_string())
            } else {
                Event::Ime(egui::ImeEvent::Commit(ch.to_string()))
            };
            match handle_one(handler, &next, b, c, store, session) {
                result @ Outcome::Copy(_) => outcome = result,
                Outcome::Handled | Outcome::Ignored => {}
                result => return result,
            }
        }
        return outcome;
    }
    handle_one(handler, event, b, c, store, session)
}
fn handle_one(
    handler: &mut dyn KeyHandler,
    event: &Event,
    b: &mut DocumentBuffer,
    c: &Config,
    store: &SnippetStore,
    session: &mut Option<Tabstops>,
) -> Outcome {
    let inserting = handler.inserting();
    let result = handler.handle(event, b, c);
    if !handler.inserting() {
        *session = None;
    } else if inserting && matches!(result, Outcome::Handled | Outcome::Copy(_)) {
        let automatic = c.has(Module::Snippets)
            && matches!(
                event,
                Event::Text(_) | Event::Ime(egui::ImeEvent::Commit(_))
            );
        store.after_input(b, session, automatic);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;

    #[test]
    fn a_command_being_typed_is_not_a_snippet() {
        let snippets = SnippetStore::shipped();
        for (text, expands) in [("ç\nsec", true), ("ç\n\\sec", false), ("$a\\sq", false)] {
            let mut buffer = DocumentBuffer::new(None, BufferKind::Document, text);
            buffer.move_to(buffer.len(), false);
            assert_eq!(
                snippets.expand(&mut buffer, false).is_some(),
                expands,
                "{text}"
            );
        }
    }

    #[test]
    fn expanded_tabstops_follow_edits_in_crlf_documents() {
        let snippets = SnippetStore::shipped();
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, "Text\r\n  sec");
        buffer.move_to(buffer.len(), false);
        let mut stops = snippets.expand(&mut buffer, false).unwrap();
        assert_eq!(buffer.rope().slice(buffer.selected()).to_string(), "Title");
        buffer.insert("Longer title", 4);
        assert!(stops.advance(&mut buffer));
        assert!(stops.finished());
        assert!(stops.navigate(&mut buffer, true));
        assert_eq!(
            buffer.rope().slice(buffer.selected()).to_string(),
            "Longer title"
        );
        assert!(stops.advance(&mut buffer));
        assert_eq!(buffer.cursor, buffer.len());
        assert_eq!(
            buffer.rope().to_string(),
            "Text\r\n  \\section{Longer title}\r\n  "
        );
    }
}
