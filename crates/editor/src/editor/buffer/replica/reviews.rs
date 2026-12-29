//! The comments of the margin.
//!
//! The idea: nothing is rewritten. Each reply, resolution and reopening is a new line in
//! a shared journal, and the conversation is the journal read in order; two people who
//! answer together do not erase each other. In: actions. Out: conversations tied to
//! stretches of the text.
use super::*;
use serde::{Deserialize, Serialize};
use yrs::{Assoc, IndexedSequence, Map, StickyIndex, updates::encoder::Encode};

const COMMENT_ORIGIN: &str = "texterm.review";
type Stamp = (u64, u64);

#[derive(Serialize, Deserialize)]
struct Anchor {
    start: Vec<u8>,
    end: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
enum Change {
    Create {
        anchor: Option<Anchor>,
        body: String,
    },
    Reply(String),
    Status(Status),
    Delete,
    /// The text that would take the place of the stretch.
    Suggest(String),
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Status {
    Open,
    Resolved,
}

#[derive(Serialize, Deserialize)]
struct Event {
    stamp: Stamp,
    #[serde(default)]
    display_name: String,
    thread: String,
    change: Change,
}

pub struct Thread {
    pub id: String,
    pub span: Option<Range<usize>>,
    pub messages: Vec<(String, String)>,
    pub resolved: bool,
    pub suggestion: Option<String>,
}

impl FileDoc {
    // Entries that do not change keep simultaneous replies and disputed states. Reading
    // them in the order of time makes the last one count, without depending on the
    // conflicts of Y.Map.
    fn events(&self) -> Vec<Event> {
        let txn = self.doc.transact();
        let mut events: Vec<Event> = self
            .comments
            .iter(&txn)
            .filter_map(|(key, value)| {
                let Out::Any(Any::String(json)) = value else {
                    return None;
                };
                let event: Event = serde_json::from_str(&json).ok()?;
                (key == event.key()).then_some(event)
            })
            .collect();
        events.sort_unstable_by_key(|e| e.stamp);
        events
    }

    fn insert_event(&self, event: Event) {
        let json = serde_json::to_string(&event).expect("serializable review");
        self.comments.insert(
            &mut self.doc.transact_mut_with(COMMENT_ORIGIN),
            event.key(),
            json,
        );
    }

    fn resolve_anchor(&self, anchor: Anchor, map: &Positions) -> Option<Range<usize>> {
        let txn = self.doc.transact();
        let offset = |bytes: &[u8]| {
            let pos = StickyIndex::decode_v1(bytes).ok()?.get_offset(&txn)?;
            let byte = pos.index as usize;
            let i = self.lf.try_byte_to_char(byte).ok()?;
            (self.lf.char_to_byte(i) == byte).then_some(i)
        };
        let start = map.editor(offset(&anchor.start)?)?;
        let end = map.editor(offset(&anchor.end)?)?;
        (start < end).then_some(start..end)
    }
}

impl Event {
    fn key(&self) -> String {
        format!("{}:{}", self.stamp.0, self.stamp.1)
    }
}

impl DocumentBuffer {
    pub fn review_revision(&self) -> u64 {
        self.file_doc().map_or(0, |f| f.review_revision)
    }

    pub fn has_reviews(&self) -> bool {
        self.file_doc()
            .is_some_and(|f| f.comments.len(&f.doc.transact()) != 0)
    }

    pub fn import_orphaned(&self, old: &Self) {
        let file = self.file_doc().unwrap();
        for mut event in old.file_doc().unwrap().events() {
            if let Change::Create { anchor, .. } = &mut event.change {
                *anchor = None;
            }
            file.insert_event(event);
        }
    }

    pub fn reviews(&self) -> Vec<Thread> {
        let Some(file) = self.file_doc() else {
            return vec![];
        };
        let map = self.positions();
        let mut threads = std::collections::BTreeMap::new();
        for event in file.events() {
            let author = if event.display_name.trim().is_empty() {
                format!("Peer {:06x}", event.stamp.1 & 0xffffff)
            } else {
                super::author_name(&event.display_name)
            };
            match event.change {
                Change::Create { anchor, body } => {
                    threads.insert(
                        event.thread.clone(),
                        Thread {
                            id: event.thread,
                            span: anchor.and_then(|a| file.resolve_anchor(a, &map)),
                            messages: vec![(author, body)],
                            resolved: false,
                            suggestion: None,
                        },
                    );
                }
                Change::Reply(body) => {
                    if let Some(t) = threads.get_mut(&event.thread) {
                        t.messages.push((author, body));
                    }
                }
                Change::Suggest(text) => {
                    if let Some(t) = threads.get_mut(&event.thread) {
                        t.suggestion = Some(text);
                    }
                }
                Change::Delete => {
                    threads.remove(&event.thread);
                }
                Change::Status(status) => {
                    if let Some(t) = threads.get_mut(&event.thread) {
                        t.resolved = status == Status::Resolved;
                    }
                }
            }
        }
        threads.into_values().collect()
    }

    fn review_event(&mut self, thread: &str, name: &str, change: Change) -> Option<()> {
        let file = self.binding.0.as_mut()?;
        let clock = file
            .events()
            .last()
            .map_or(0, |e| e.stamp.0)
            .checked_add(1)?;
        file.insert_event(Event {
            stamp: (clock, file.doc.client_id().get()),
            display_name: if name.trim().is_empty() {
                String::new()
            } else {
                super::author_name(name)
            },
            thread: thread.into(),
            change,
        });
        file.review_revision += 1;
        Some(())
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn create_review(&mut self, span: Range<usize>, body: &str) -> Option<String> {
        self.create_review_as(span, body, "")
    }

    pub fn create_review_as(
        &mut self,
        span: Range<usize>,
        body: &str,
        name: &str,
    ) -> Option<String> {
        if span.is_empty() || body.trim().is_empty() {
            return None;
        }
        let map = self.positions();
        let file = self.file_doc()?;
        let anchor = {
            let txn = file.doc.transact();
            let sticky = |i, assoc| {
                let byte = file.lf.try_char_to_byte(map.source(i)?).ok()?;
                Some(
                    file.text
                        .sticky_index(&txn, u32::try_from(byte).ok()?, assoc)?
                        .encode_v1(),
                )
            };
            Anchor {
                start: sticky(span.start, Assoc::After)?,
                end: sticky(span.end, Assoc::Before)?,
            }
        };
        let id = yrs::uuid_v4().to_string();
        self.review_event(
            &id,
            name,
            Change::Create {
                anchor: Some(anchor),
                body: body.into(),
            },
        )?;
        Some(id)
    }

    pub fn reply_review(&mut self, id: &str, body: &str, name: &str) -> Option<()> {
        if body.trim().is_empty() {
            return None;
        }
        self.review_event(id, name, Change::Reply(body.into()))
    }

    pub fn suggest_review(&mut self, id: &str, text: &str, name: &str) -> Option<()> {
        self.review_event(id, name, Change::Suggest(text.replace("\r\n", "\n")))
    }

    /// Writes the suggestion in the text of everyone, and the thread is resolved.
    pub fn accept_review(&mut self, id: &str) -> Option<()> {
        let thread = self.reviews().into_iter().find(|thread| thread.id == id)?;
        self.replace(thread.span?, &thread.suggestion?);
        self.resolve_review(id, true)
    }

    pub fn delete_review(&mut self, id: &str) -> Option<()> {
        self.review_event(id, "", Change::Delete)
    }

    pub fn resolve_review(&mut self, id: &str, resolved: bool) -> Option<()> {
        self.review_event(
            id,
            "",
            Change::Status(if resolved {
                Status::Resolved
            } else {
                Status::Open
            }),
        )
    }
}
