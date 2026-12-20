//! Session-only presence. Offsets on the wire count LF-normalized Unicode scalars.
use super::{Frame, FrameKind};
use crate::editor::buffer::DocumentBuffer;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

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
    pub fn update(&mut self, now: Instant, cursor: Cursor) -> Option<Frame> {
        if self.last.as_ref().is_some_and(|(sent, old)| {
            old.file_id == cursor.file_id
                && now.duration_since(*sent) < if old == &cursor { TTL / 3 } else { PERIOD }
        }) {
            return None;
        }
        let payload = serde_json::to_vec(&cursor).ok()?;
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
            .map(|(_, c)| {
                let mut c = c.clone();
                (c.cursor, c.selection) = b.remote_offsets(c.cursor, c.selection);
                c
            })
            .collect()
    }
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
    };
    let frame = relay(9, p.update(now, c.clone()).unwrap()).unwrap();
    c.cursor = 1;
    assert!(p.update(now + PERIOD / 2, c.clone()).is_none());
    assert!(p.update(now + PERIOD, c).is_some());
    let b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂");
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
