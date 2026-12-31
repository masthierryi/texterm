//! Who is in the session, where the cursor of each one is, and the chat.
//!
//! The idea: this is not the document; nothing is kept and what is lost comes back in the
//! next notice. The cursor is tied to a character of the shared text, and so the edit and
//! the cursor may arrive in any order. In: positions. Out: the ones of the others, up to
//! eight seconds after the last notice.
use super::{Frame, FrameKind};
use crate::editor::buffer::{DocumentBuffer, replica::author_name};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use yrs::StickyIndex;

const PERIOD: Duration = Duration::from_millis(67);
const TTL: Duration = Duration::from_secs(8);

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub display_name: String,
    pub accent: [u8; 3],
    pub file_id: Option<String>,
    pub cursor: usize,
    pub selection: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relative: Option<Relative>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Relative {
    head: StickyIndex,
    anchor: Option<StickyIndex>,
}

impl Cursor {
    pub fn local(profile: &(String, [u8; 3]), file_id: Option<String>, b: &DocumentBuffer) -> Self {
        let (cursor, selection) = if file_id.is_some() {
            b.local_offsets()
        } else {
            (0, None)
        };
        Self {
            display_name: profile.0.clone(),
            accent: profile.1,
            file_id,
            cursor,
            selection,
            relative: None,
        }
    }

    fn relative(&self, b: &DocumentBuffer) -> Option<Relative> {
        self.file_id.as_ref()?;
        let file = b.file_doc()?;
        Some(Relative {
            head: file.cursor_anchor(self.cursor)?,
            anchor: self.selection.and_then(|i| file.cursor_anchor(i)),
        })
    }

    fn resolve(&self, b: &DocumentBuffer) -> Option<Self> {
        let mut c = self.clone();
        if let Some(relative) = &self.relative {
            let file = b.file_doc()?;
            // An unknown item may be on its way. The absolute position of a newer text is
            // never applied to the older one of who receives.
            c.cursor = file.cursor_scalar(&relative.head)?;
            c.selection = relative
                .anchor
                .as_ref()
                .and_then(|pos| file.cursor_scalar(pos));
        }
        (c.cursor, c.selection) = b.remote_offsets(c.cursor, c.selection);
        Some(c)
    }
}

/// A line of the chat of the session. It travels as presence does: it is never written,
/// is not part of any document, and the versions that do not know it skip it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ChatLine {
    pub chat: String,
    pub display_name: String,
    pub accent: [u8; 3],
    /// Written here, or by somebody else.
    #[serde(skip)]
    pub is_mine: bool,
}

/// The characters of a line and the lines kept.
pub const CHAT_LENGTH: usize = 220;
const CHAT_LINES: usize = 300;

impl ChatLine {
    fn clean(mut self) -> Option<Self> {
        // The lines stay separate; what is around them does not.
        let lines = self.chat.lines().map(|line| {
            let words = line.split_whitespace();
            words.collect::<Vec<_>>().join(" ")
        });
        let text = lines.filter(|line| !line.is_empty()).collect::<Vec<_>>();
        self.chat = text
            .join("\n")
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .take(CHAT_LENGTH)
            .collect();
        self.display_name = author_name(&self.display_name);
        (!self.chat.is_empty()).then_some(self)
    }
}

/// Whether a text calls somebody: `@Ana` or `@ana.souza` for Ana Souza.
pub fn mentions(text: &str, name: &str) -> bool {
    use crate::symbols::fold;
    let name = fold(name);
    let first = name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let joined: Vec<String> = ["", ".", "_", "-"]
        .iter()
        .map(|mark| name.split_whitespace().collect::<Vec<_>>().join(mark))
        .collect();
    fold(text).split('@').skip(1).any(|call| {
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-');
        let called: String = call.chars().take_while(|c| is_word(*c)).collect();
        let called = called.trim_end_matches(['.', '-']);
        !called.is_empty()
            && (called == first || called == "all" || joined.iter().any(|n| n == called))
    })
}

/// A cursor that is lost comes back in the next notice, and a line does not: only the limit
/// of the connection counts for it.
pub fn is_chat(frame: &Frame) -> bool {
    serde_json::from_slice::<ChatLine>(&frame.payload).is_ok()
}

pub fn relay(id: u64, mut frame: Frame) -> Option<Frame> {
    if let Ok(line) = serde_json::from_slice::<ChatLine>(&frame.payload) {
        frame.payload = serde_json::to_vec(&line.clean()?).ok()?;
        frame.transfer_id = Some(id);
        return Some(frame);
    }
    let mut cursor: Cursor = serde_json::from_slice(&frame.payload).ok()?;
    cursor.display_name = author_name(&cursor.display_name);
    if cursor.file_id.as_ref().is_some_and(|k| k.len() > 128) {
        return None;
    }
    frame.payload = serde_json::to_vec(&cursor).ok()?;
    frame.transfer_id = Some(id);
    Some(frame)
}
pub fn departed(id: u64) -> Frame {
    Frame {
        kind: FrameKind::Awareness,
        transfer_id: Some(id),
        payload: Vec::new(),
    }
}

#[derive(Default)]
pub struct Presence {
    last: Option<(Instant, Cursor)>,
    peers: HashMap<u64, (Instant, Cursor)>,
    pub chat: Vec<ChatLine>,
    /// The lines of the others since the chat was on the screen.
    pub unread: usize,
}
impl Presence {
    pub fn update(
        &mut self,
        now: Instant,
        mut cursor: Cursor,
        b: &DocumentBuffer,
    ) -> Option<Frame> {
        if self.last.as_ref().is_some_and(|(sent, old)| {
            old.file_id == cursor.file_id
                && now.duration_since(*sent) < if old == &cursor { TTL / 3 } else { PERIOD }
        }) {
            return None;
        }
        // Goes through the sequence of Yrs only when publishing, and not on each frame.
        cursor.relative = cursor.relative(b);
        let payload = serde_json::to_vec(&cursor).ok()?;
        cursor.relative = None;
        self.last = Some((now, cursor));
        Some(Frame {
            kind: FrameKind::Awareness,
            transfer_id: None,
            payload,
        })
    }
    pub fn receive(&mut self, now: Instant, frame: Frame) {
        let Some(id) = frame.transfer_id else { return };
        if frame.payload.is_empty() {
            self.peers.remove(&id);
        } else if let Ok(line) = serde_json::from_slice::<ChatLine>(&frame.payload) {
            if let Some(line) = line.clean() {
                self.unread += 1;
                self.keep(line);
            }
        } else if let Ok(mut c) = serde_json::from_slice::<Cursor>(&frame.payload) {
            c.display_name = author_name(&c.display_name);
            self.peers.insert(id, (now, c));
        }
    }
    /// The frame that takes a line to all the others.
    pub fn say(&mut self, text: &str, profile: &(String, [u8; 3])) -> Option<Frame> {
        let line = ChatLine {
            chat: text.to_owned(),
            display_name: profile.0.clone(),
            accent: profile.1,
            is_mine: true,
        }
        .clean()?;
        let payload = serde_json::to_vec(&line).ok()?;
        self.keep(line);
        Some(Frame {
            kind: FrameKind::Awareness,
            transfer_id: None,
            payload,
        })
    }
    fn keep(&mut self, line: ChatLine) {
        if self.chat.len() >= CHAT_LINES {
            self.chat.remove(0);
        }
        self.chat.push(line);
    }
    /// After reconnecting the people come back, and the conversation stays.
    pub fn forget_peers(&mut self) {
        self.peers.clear();
        self.last = None;
    }
    /// The names that can be called with `@`.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .peers
            .values()
            .map(|(_, c)| c.display_name.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }
    pub fn expire(&mut self, now: Instant) {
        self.peers
            .retain(|_, (seen, _)| now.duration_since(*seen) < TTL)
    }
    pub fn count(&self) -> usize {
        self.peers.len() + 1
    }
    pub fn visible(&self, id: &str, b: &DocumentBuffer) -> Vec<Cursor> {
        self.peers
            .values()
            .filter(|(_, c)| c.file_id.as_deref() == Some(id))
            .filter_map(|(_, c)| c.resolve(b))
            .collect()
    }
}

#[test]
fn two_guests_keep_independent_cursors_across_interleaved_text_and_presence() {
    use crate::editor::buffer::BufferKind;
    use std::time::{Duration, Instant};

    let mut host = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\nabc");
    host.seed_shared_text("main").unwrap();
    let full = |b: &DocumentBuffer| b.shared_diff(&yrs::StateVector::default());
    let peer = |b: &DocumentBuffer| {
        let mut copy = DocumentBuffer::new(None, BufferKind::Document, "");
        copy.join_shared_text("main", true, &full(b)).unwrap();
        copy
    };
    let mut a = peer(&host);
    let mut b = peer(&host);
    a.move_to(2, false);
    b.move_to(9, false);
    b.move_to(11, true);
    let mut peers = Presence::default();
    let mut senders = [Presence::default(), Presence::default()];
    let now = Instant::now();
    let mut send = |peers: &mut Presence, id: usize, guest: &DocumentBuffer, tick: u64| {
        let cursor = Cursor::local(
            &("Guest".into(), [id as u8, 1, 2]),
            Some("main".into()),
            guest,
        );
        let time = now + Duration::from_millis(tick * 100);
        let frame = senders[id].update(time, cursor, guest).unwrap();
        peers.receive(time, relay(id as u64 + 1, frame).unwrap());
    };
    let positions = |peers: &Presence, host: &DocumentBuffer| {
        let mut shown = peers.visible("main", host);
        shown.sort_by_key(|c| c.accent);
        shown
            .into_iter()
            .map(|c| (c.cursor, c.selection))
            .collect::<Vec<_>>()
    };
    send(&mut peers, 0, &a, 0);
    send(&mut peers, 1, &b, 0);
    assert_eq!(positions(&peers, &host), [(2, None), (11, Some(9))]);

    // The edit of A reaches the host first. B still moves in the old replica.
    a.replace(0..0, "é🙂");
    a.move_to(4, false);
    host.merge_shared_text(&full(&a), &mut None).unwrap();
    send(&mut peers, 0, &a, 1);
    assert_eq!(positions(&peers, &host), [(4, None), (13, Some(11))]);
    b.move_to(10, true);
    send(&mut peers, 1, &b, 1);
    let expected = [(4, None), (12, Some(11))];
    assert_eq!(positions(&peers, &host), expected);
    b.merge_shared_text(&full(&host), &mut None).unwrap();
    send(&mut peers, 1, &b, 2);
    assert_eq!(positions(&peers, &host), expected);
}

#[test]
fn throttled_presence_clamps_out_of_order_offsets_and_expires() {
    use crate::editor::buffer::BufferKind;
    let now = Instant::now();
    let mut p = Presence::default();
    let mut c = Cursor {
        display_name: "ç ã é\n\u{202e}!".into(),
        accent: [12, 34, 56],
        file_id: Some("abc".into()),
        cursor: 50,
        selection: Some(usize::MAX),
        relative: None,
    };
    let b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂");
    let frame = relay(9, p.update(now, c.clone(), &b).unwrap()).unwrap();
    c.cursor = 1;
    assert!(p.update(now + PERIOD / 2, c.clone(), &b).is_none());
    assert!(p.update(now + PERIOD, c, &b).is_some());
    p.receive(now, frame.clone());
    assert!(p.visible("other", &b).is_empty());
    let shown = p.visible("abc", &b);
    assert_eq!(shown[0].display_name, "ç ã é");
    assert_eq!(
        (shown[0].cursor, shown[0].selection),
        (b.len(), Some(b.len()))
    );
    assert_eq!(author_name(&"é".repeat(90)).chars().count(), 24);
    p.expire(now + TTL);
    assert_eq!(p.count(), 1);
    p.receive(now, frame);
    p.receive(now, departed(9));
    assert_eq!(p.count(), 1);
}

#[test]
fn chat_lines_are_cleaned_relayed_and_not_confused_with_cursors() {
    let profile = ("Ana Souza".to_owned(), [1, 2, 3]);
    let mut ana = Presence::default();
    assert!(ana.say(" \n ", &profile).is_none());
    let long = format!("olá\n@José 😀 {}", "ã".repeat(900));
    let frame = ana.say(&long, &profile).unwrap();
    // The host accepts presence frames of up to 1 KiB.
    assert!(frame.payload.len() <= 1024, "{}", frame.payload.len());
    let mut jose = Presence::default();
    jose.receive(Instant::now(), relay(7, frame).unwrap());
    assert_eq!((jose.chat.len(), jose.unread, jose.count()), (1, 1, 1));
    assert!(jose.chat[0].chat.starts_with("olá\n@José 😀 ã") && !jose.chat[0].is_mine);
    assert!(ana.chat[0].is_mine);
    assert!(mentions(&jose.chat[0].chat, "José Lima") && !mentions(&jose.chat[0].chat, "Joana"));
    assert!(mentions("veja, @ana.souza.", "Ana Souza") && mentions("@all", "Ana"));
    assert!(!mentions("ana@site.org", "Ana"));
}
