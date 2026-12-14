use practice_core::focus::{
    active_focus, create_focus, finish_focus, past_focuses, set_focus_items,
};
use practice_core::tags::{delete_or_archive, get_or_create_tag, merge_tags, TagKind};
use practice_core::{open, open_in_memory, Error, Instrument};
use rusqlite::Connection;

const G: Option<Instrument> = Some(Instrument::Guitar);

fn piece(conn: &Connection, name: &str) -> String {
    get_or_create_tag(conn, name, G, TagKind::Piece).unwrap()
}

#[test]
fn create_and_read_active() {
    let conn = open_in_memory().unwrap();
    let (a, b, c) = (
        piece(&conn, "Alpha"),
        piece(&conn, "Beta"),
        piece(&conn, "Gamma"),
    );
    create_focus(&conn, "Blues chops", G, &[a.clone(), b.clone(), c.clone()]).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.name, "Blues chops");
    assert_eq!(f.item_ids, vec![a, b, c]);
    assert!(active_focus(&conn, Instrument::Piano).unwrap().is_none());
}

#[test]
fn second_active_focus_is_refused() {
    let conn = open_in_memory().unwrap();
    create_focus(&conn, "One", G, &[]).unwrap();
    match create_focus(&conn, "Two", G, &[]) {
        Err(Error::Invalid(m)) => assert!(m.contains("already has an active focus"), "{m}"),
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn reorder_and_remove_keeps_history() {
    let mut conn = open_in_memory().unwrap();
    let (a, b, c) = (
        piece(&conn, "Alpha"),
        piece(&conn, "Beta"),
        piece(&conn, "Gamma"),
    );
    let id = create_focus(&conn, "F", G, &[a.clone(), b.clone(), c.clone()]).unwrap();
    set_focus_items(&mut conn, &id, &[c.clone(), a.clone()]).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![c.clone(), a.clone()]);
    let removed: Option<String> = conn
        .query_row(
            "SELECT removed_at FROM focus_items WHERE focus_id = ?1 AND tag_id = ?2",
            [&id, &b],
            |r| r.get(0),
        )
        .unwrap();
    assert!(removed.is_some());
    // Re-adding a removed tag restores it.
    set_focus_items(&mut conn, &id, &[b.clone(), c.clone()]).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![b, c]);
}

#[test]
fn finish_moves_to_past() {
    let conn = open_in_memory().unwrap();
    let id = create_focus(&conn, "Old", G, &[]).unwrap();
    finish_focus(&conn, &id).unwrap();
    assert!(active_focus(&conn, Instrument::Guitar).unwrap().is_none());
    let past = past_focuses(&conn).unwrap();
    assert_eq!(past[0].name, "Old");
    assert!(past[0].ended_at.is_some());
    create_focus(&conn, "New", G, &[]).unwrap();
}

#[test]
fn merge_moves_focus_item() {
    let mut conn = open_in_memory().unwrap();
    let (x, y) = (piece(&conn, "Ex"), piece(&conn, "Why"));
    create_focus(&conn, "F", G, std::slice::from_ref(&x)).unwrap();
    merge_tags(&mut conn, &y, &x).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![y]);
}

#[test]
fn merge_when_both_tags_in_focus_keeps_one_item() {
    let mut conn = open_in_memory().unwrap();
    let (x, y) = (piece(&conn, "Ex"), piece(&conn, "Why"));
    create_focus(&conn, "F", G, &[x.clone(), y.clone()]).unwrap();
    merge_tags(&mut conn, &y, &x).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![y]);
}

#[test]
fn delete_focus_only_tag_archives() {
    let conn = open_in_memory().unwrap();
    let z = piece(&conn, "Zed");
    create_focus(&conn, "F", G, std::slice::from_ref(&z)).unwrap();
    assert!(!delete_or_archive(&conn, &z).unwrap());
    let archived: bool = conn
        .query_row("SELECT archived FROM tags WHERE id = ?1", [&z], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(archived);
}

#[test]
fn migrates_v1_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v1.db");
    {
        let conn = open(&path).unwrap();
        conn.execute_batch("DROP TABLE focus_items; DROP TABLE focuses; PRAGMA user_version = 1;")
            .unwrap();
    }
    let conn = open(&path).unwrap();
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('focuses', 'focus_items')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 2);
    let v: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, 2);
}
