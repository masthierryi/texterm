//! Session-only presence. Keep LF scalar offsets for older peers, but anchor
//! live cursors to Yrs items so edits and awareness can arrive independently.
use super::{Frame, FrameKind};
use crate::editor::buffer::DocumentBuffer;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use yrs::StickyIndex;

const PERIOD: Duration = Duration::from_millis(67);
const TTL: Duration = Duration::from_secs(8);

pub(crate) fn sanitize(name: &str) -> String {
    let text: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
        .take(24)
        .collect();
    if text.trim().is_empty() {
        "Guest".into()
    } else {
        text.trim().to_owned()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub(crate) struct Cursor {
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
            // An unknown item may still be in flight. Never project a newer
            // document's absolute offset onto the older receiver text.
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

pub(super) fn relay(id: u64, mut frame: Frame) -> Option<Frame> {
    let mut cursor: Cursor = serde_json::from_slice(&frame.payload).ok()?;
    cursor.display_name = sanitize(&cursor.display_name);
    if cursor.file_id.as_ref().is_some_and(|k| k.len() > 128) {
        return None;
    }
    frame.payload = serde_json::to_vec(&cursor).ok()?;
    frame.transfer_id = Some(id);
    Some(frame)
}
pub(super) fn departed(id: u64) -> Frame {
    Frame {
        kind: FrameKind::Awareness,
        transfer_id: Some(id),
        payload: Vec::new(),
    }
}

#[derive(Default)]
pub(super) struct Presence {
    last: Option<(Instant, Cursor)>,
    peers: HashMap<u64, (Instant, Cursor)>,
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
        // Only walk the Yrs sequence at publish time, not on every UI pass.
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
        } else if let Ok(mut c) = serde_json::from_slice::<Cursor>(&frame.payload) {
            c.display_name = sanitize(&c.display_name);
            self.peers.insert(id, (now, c));
        }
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

    let mut host = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂\r\nabc");
    host.seed_shared_text("main").unwrap();
    let full = |b: &DocumentBuffer| b.shared_diff(&yrs::StateVector::default());
    let peer = |b: &DocumentBuffer| {
        let mut copy = DocumentBuffer::new(None, BufferKind::Tex, "");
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

    // A's edit reaches the host first. B is still moving on the old replica.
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
    let b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂");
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
    assert_eq!(sanitize(&"é".repeat(90)).chars().count(), 24);
    p.expire(now + TTL);
    assert_eq!(p.count(), 1);
    p.receive(now, frame);
    p.receive(now, departed(9));
    assert_eq!(p.count(), 1);
}
