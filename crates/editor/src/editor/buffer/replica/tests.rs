use super::*;
use crate::editor::buffer::BufferKind;
use crate::snippets::store::SnippetStore;
use yrs::{GetString, Map};

fn writer(raw: &str) -> DocumentBuffer {
    let mut b = DocumentBuffer::new(None, BufferKind::Document, raw);
    FileDoc::from_disk_seed(&b).attach(&mut b).unwrap();
    b
}

#[test]
fn gui_save_refuses_server_owned_project() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("ç ã é 😀.tex");
    std::fs::write(&path, "original")?;
    let mut buffer = writer("new");
    let server = crate::files::writer_lock::ProjectWriter::acquire(dir.path())?;
    assert_eq!(
        buffer.save_to(path.clone()).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(std::fs::read_to_string(&path)?, "original");
    drop(server);
    buffer.save_to(path.clone())?;
    assert_eq!(std::fs::read_to_string(path)?, "new");
    Ok(())
}

fn file(b: &DocumentBuffer) -> &FileDoc {
    b.file_doc().unwrap()
}

#[test]
fn threaded_reviews_follow_concurrent_edits_and_orphan_on_deletion() {
    let mut a = writer("abç ã é 😀xy");
    let id = a.create_review_as(2..9, "first", "Host").unwrap();
    assert!(!file(&a).undo.can_undo());
    let mut b = peer(&a);
    a.replace(0..0, "😀");
    b.replace(1..2, "");
    a.reply_review(&id, "one", "Host").unwrap();
    b.reply_review(&id, "two", "Host").unwrap();
    exchange(&mut a, &mut b);
    for tab in [&a, &b] {
        let t = tab.reviews().pop().unwrap();
        assert_eq!(t.messages.len(), 3);
        assert_eq!(tab.rope().slice(t.span.unwrap()), "ç ã é 😀");
    }
    a.replace(0..a.len(), "");
    exchange(&mut a, &mut b);
    assert!(b.reviews()[0].span.is_none());
}

#[test]
fn review_status_lww_and_replay() {
    let mut a = writer("ç ã é 😀");
    let id = a.create_review_as(0..1, "start", "Host").unwrap();
    let mut b = peer(&a);
    a.resolve_review(&id, true).unwrap();
    b.resolve_review(&id, false).unwrap();
    let expected = file(&a).doc.client_id().get() > file(&b).doc.client_id().get();
    let replay = diff(&a, &b);
    exchange(&mut a, &mut b);
    b.apply_remote(&replay, &mut None, None).unwrap();
    assert_eq!(a.reviews()[0].resolved, expected);
    assert_eq!(b.reviews()[0].resolved, expected);
    b.resolve_review(&id, !expected).unwrap();
    exchange(&mut a, &mut b);
    assert_ne!(a.reviews()[0].resolved, expected);
}

fn diff(from: &DocumentBuffer, to: &DocumentBuffer) -> FileUpdate {
    file(from).diff(&file(to).state_vector())
}

fn peer(source: &DocumentBuffer) -> DocumentBuffer {
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
    let src = file(source);
    FileDoc::empty_for_client(src.file_id().clone(), src.line_ending())
        .attach(&mut b)
        .unwrap();
    assert_ne!(src.doc.client_id(), file(&b).doc.client_id());
    assert_eq!(file(&b).state_vector(), StateVector::default());
    b.apply_remote(&diff(source, &b), &mut None, None).unwrap();
    assert_eq!(source.rope(), b.rope());
    assert!(!file(&b).undo.can_undo());
    b
}

fn check(b: &DocumentBuffer) {
    let f = file(b);
    let lf = f.text.get_string(&f.doc.transact());
    assert_eq!(normalize_source_lf(&b.rope().to_string()).0, lf);
    assert_eq!(f.lf, lf);
    assert!(!lf.contains('\r'));
    assert!(f.pending.lock().unwrap().is_empty());
}

fn exchange(a: &mut DocumentBuffer, b: &mut DocumentBuffer) {
    let ab = diff(a, b);
    let ba = diff(b, a);
    b.apply_remote(&ab, &mut None, None).unwrap();
    a.apply_remote(&ba, &mut None, None).unwrap();
    check(a);
    check(b);
    assert_eq!(
        a.rope().to_string().as_bytes(),
        b.rope().to_string().as_bytes()
    );
    assert_eq!(file(a).state_vector(), file(b).state_vector());
}

#[test]
fn concurrent_edits_snippets_undo_and_crlf_converge() {
    let raw = "ç ã é 🦀\r\n👩‍💻\r\n";
    let mut a = writer(raw);
    let mut b = peer(&a);
    let store =
        SnippetStore::parse("[tex]\nx = [{ on = 'wrap', options = 'w', to = '[${1:é}]/$1/$0' }]")
            .unwrap();
    let mut seed = 0x5ae0_f12a_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    let mut counts = [0; 5];
    for i in 0..120 {
        let buf = if next() % 2 == 0 { &mut a } else { &mut b };
        let at = next() % (buf.len() + 1);
        let action = next() % 5;
        counts[action] += 1;
        match action {
            0 if at < buf.len() => buf.replace(at..(at + 1 + next() % 5).min(buf.len()), ""),
            1 => {
                buf.replace(at..at, "\nwrap");
                let mut stops = store.expand(buf, false).unwrap();
                buf.insert("👩‍💻", 4);
                assert!(stops.sync(buf));
            }
            2 => buf.undo(),
            _ => buf.replace(at..at, ["ç", "é🦀", "\n", "ã👩‍💻"][next() % 4]),
        }
        check(buf);
        if i % 6 == 5 {
            exchange(&mut a, &mut b);
        }
    }
    assert!(counts.iter().all(|n| *n > 0));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("renamed.tex");
    let id = file(&b).file_id().clone();
    b.save_to(path.clone()).unwrap();
    assert_eq!(file(&b).file_id(), &id);
    let disk = std::fs::read_to_string(path).unwrap();
    assert_eq!(disk, file(&a).lf.to_string().replace('\n', "\r\n"));
}

#[test]
fn byte_offsets_at_every_scalar_boundary() {
    let mut a = writer("ç ã é🚀👩‍👩‍👧‍👦\r\nfim");
    let mut b = peer(&a);
    assert_eq!(file(&a).doc.offset_kind(), OffsetKind::Bytes);
    let original = a.rope().clone();
    for at in 0..=a.len() {
        if a.splits_crlf(at) {
            continue;
        }
        a.replace(at..at, "🦀");
        exchange(&mut a, &mut b);
        assert_eq!(b.rope().char(at), '🦀');
        b.replace(at..at + 1, "");
        exchange(&mut a, &mut b);
        assert_eq!(a.rope(), &original);
    }
}

#[test]
fn bom_stays_outside_lf_coordinates_during_remote_replacements() {
    let mut a = writer("\u{feff}ç\r\n👩‍💻");
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
    FileDoc::empty_for_client(file(&a).file_id().clone(), LineEnding::Crlf)
        .attach(&mut b)
        .unwrap();
    b.apply_remote(&diff(&a, &b), &mut None, None).unwrap();
    assert_eq!(b.rope(), "ç\r\n👩‍💻");
    b.replace(0..3, "ã é\n");
    let changes = a.trace_mutations();
    a.apply_remote(&diff(&b, &a), &mut None, None).unwrap();
    assert_eq!(a.rope(), "\u{feff}ã é\r\n👩‍💻");
    assert_eq!(changes.try_recv().unwrap().2, 0..2);
    check(&a);
    check(&b);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "reentrant FileDoc write")]
fn nested_writer_is_rejected_before_locking() {
    let mut a = writer("text");
    let doc = file(&a).doc.clone();
    let _guard = doc.transact_mut();
    a.undo();
}

#[test]
fn undo_is_local_to_one_text_root_even_after_rename() {
    let mut a = writer("seed");
    let mut other = writer("seed");
    let mut b = peer(&a);
    assert_ne!(file(&a).file_id(), file(&other).file_id());
    assert_ne!(file(&a).doc.client_id(), file(&other).doc.client_id());
    assert!(a.clone().file_doc().is_none());
    assert!(
        other
            .apply_remote(&diff(&a, &other), &mut None, None)
            .is_err()
    );
    a.replace(0..0, "A");
    other.replace(0..0, "B");
    b.replace(4..4, "R");
    exchange(&mut a, &mut b);
    let comments = file(&a).doc.get_or_insert_map("comments");
    comments.insert(
        &mut file(&a).doc.transact_mut_with("metadata"),
        "1",
        "review",
    );
    a.path = Some("new-name.tex".into());
    a.undo();
    assert_eq!(a.rope(), "seedR");
    assert_eq!(other.rope(), "Bseed");
    assert!(!file(&a).undo.can_undo());
    assert_eq!(comments.len(&file(&a).doc.transact()), 1);
    a.redo();
    assert_eq!(a.rope(), "AseedR");
    exchange(&mut a, &mut b);
    b.undo();
    assert_eq!(b.rope(), "Aseed");
    check(&b);
}

#[test]
fn sticky_fields_and_mirrors_follow_concurrent_edits_and_drop_orphans() {
    let mut a = writer("ç ã é\r\nwrap");
    let store = SnippetStore::parse(
        "[tex]\nx = [{ on = 'wrap', options = 'w', to = '[${1:👩‍💻}]/$1/($2)$0' }]",
    )
    .unwrap();
    a.move_to(a.len(), false);
    let mut stops = store.expand(&mut a, false);
    let mut b = peer(&a);
    a.insert("🚀", 4);
    assert!(stops.as_mut().unwrap().sync(&mut a));
    b.replace(0..0, "é🙂\n");
    a.apply_remote(&diff(&b, &a), &mut stops, None).unwrap();
    assert_eq!(a.rope().char(a.cursor - 1), '🚀');
    assert!(stops.as_mut().unwrap().sync(&mut a));
    b.apply_remote(&diff(&a, &b), &mut None, None).unwrap();
    let mirror = stops.as_ref().unwrap().ranges().nth(1).unwrap().clone();
    assert_eq!(b.rope().slice(mirror.clone()), "🚀");
    b.replace(mirror, "");
    a.apply_remote(&diff(&b, &a), &mut stops, None).unwrap();
    assert_eq!(stops.as_ref().unwrap().ranges().count(), 3);
    assert!(stops.as_mut().unwrap().advance(&mut a));
    let gap = a.cursor;
    b.replace(gap..gap, "👩‍💻");
    a.apply_remote(&diff(&b, &a), &mut stops, None).unwrap();
    assert_eq!(a.cursor, gap + 3);
    assert!(stops.as_mut().unwrap().sync(&mut a));
    b.replace(gap - 1..gap + 4, "");
    a.apply_remote(&diff(&b, &a), &mut stops, None).unwrap();
    assert!(stops.is_none());
    check(&a);
}

#[test]
fn deleting_selected_field_ends_session() {
    let mut a = writer("a👩‍💻z");
    let mut b = peer(&a);
    let mut stops = Some(Tabstops::start(&mut a, 1..4, vec![4..5, 5..5]));
    b.replace(0..5, "ç");
    a.apply_remote(&diff(&b, &a), &mut stops, None).unwrap();
    assert!(stops.is_none());
    assert!(a.cursor <= a.len());
    check(&a);
}

#[test]
fn remote_structural_changes_drain_after_unlock_and_invalidate_layout() {
    let mut a = writer("\\section{A}\nbody\n\\section{B}\nmore");
    let mut b = peer(&a);
    a.fold_all();
    assert!(a.collapsed.contains(&0));
    let mut heights = HeightMap::new(4, 10.);
    heights.set(1, 60.);
    heights.commit();
    let doc = file(&a).doc.clone();
    let (send, changes) = std::sync::mpsc::channel();
    a.on_mutation = Some(Arc::new(move |origin, _, range, text| {
        assert!(doc.try_transact().is_ok());
        send.send((origin, range, text.to_string())).unwrap();
    }));
    b.replace(0..b.line_end(0), "plain\nç");
    b.replace(b.len()..b.len(), "\nend");
    let update = diff(&b, &a);
    a.apply_remote(&update, &mut None, Some(&mut heights))
        .unwrap();
    let edits = changes.try_iter().collect::<Vec<_>>();
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|(o, _, _)| *o == MutationOrigin::Remote));
    assert_eq!(a.rope(), b.rope());
    assert!(!a.collapsed.contains(&0));
    assert!(a.collapsed.contains(&3));
    assert_eq!(*a.cached_folds(), a.folds());
    assert_eq!(heights.top(6), 60.);
    a.apply_remote(&update, &mut None, Some(&mut heights))
        .unwrap();
    assert!(changes.try_recv().is_err());
    assert!(!file(&a).undo.can_undo());
    check(&a);
}
