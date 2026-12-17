use chrono::{DateTime, FixedOffset};
use practice_core::focus::{
    active_focus, create_focus, finish_focus, focus_totals, focus_view, hide_rusty, nudges,
    past_focuses, set_focus_items, unhide_rusty,
};
use practice_core::sessions::{add_session, NewSegment, NewSession};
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
    assert_eq!(v, practice_core::db::SCHEMA_VERSION);
    let clips: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('clips', 'clip_tags')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(clips, 2, "v3 tables added too");
}

fn ts(s: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(s).unwrap()
}

fn play(
    conn: &mut Connection,
    inst: Instrument,
    start: &str,
    minutes: i64,
    tags: &[&String],
    notes: Option<&str>,
) {
    let st = ts(start);
    add_session(
        conn,
        &NewSession {
            instrument: inst,
            notes: None,
            segments: vec![NewSegment {
                started_at: st,
                ended_at: st + chrono::Duration::minutes(minutes),
                duration_seconds: minutes * 60,
                tag_ids: tags.iter().map(|t| (*t).clone()).collect(),
                notes: notes.map(str::to_string),
                metronome_used: false,
                bpm: None,
            }],
        },
    )
    .unwrap();
}

/// Guitar focus over the given items, backdated to 2026-12-01.
fn backdated_focus(conn: &Connection, items: &[String]) -> String {
    let id = create_focus(conn, "Dec", G, items).unwrap();
    conn.execute(
        "UPDATE focuses SET started_at = '2026-12-01T00:00:00+00:00' WHERE id = ?1",
        [&id],
    )
    .unwrap();
    conn.execute(
        "UPDATE focus_items SET added_at = '2026-12-01T00:00:00+00:00' WHERE focus_id = ?1",
        [&id],
    )
    .unwrap();
    id
}

const WEEK: &str = "2026-12-01T00:00:00+00:00";

#[test]
fn view_lists_items_in_order_with_facts() {
    let mut conn = open_in_memory().unwrap();
    let (a, b, c) = (
        piece(&conn, "Alpha"),
        piece(&conn, "Beta"),
        piece(&conn, "Gamma"),
    );
    backdated_focus(&conn, &[a.clone(), b.clone()]);
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        30,
        &[&a],
        Some("fix bar 9"),
    );
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-05T10:00:00+00:00",
        20,
        &[&a, &b],
        None,
    );
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-05T11:00:00+00:00",
        15,
        &[&c],
        None,
    );
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items.len(), 2);
    assert_eq!(v.items[0].name, "Alpha");
    assert_eq!(v.items[0].kind, "piece");
    assert_eq!(v.items[0].seconds_in_focus, 2400.0);
    assert_eq!(v.items[0].last_note.as_deref(), Some("fix bar 9"));
    assert_eq!(v.items[1].name, "Beta");
    assert_eq!(v.items[1].seconds_in_focus, 600.0);
    assert_eq!(v.week_focus_seconds, 3000.0);
    assert_eq!(v.week_other_seconds, 900.0);
}

#[test]
fn never_played_item() {
    let conn = open_in_memory().unwrap();
    let d = piece(&conn, "Delta");
    create_focus(&conn, "F", G, &[d]).unwrap();
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items[0].last_played, None);
    assert_eq!(v.items[0].seconds_in_focus, 0.0);
    assert_eq!(v.items[0].last_note, None);
    assert!(focus_view(&conn, Instrument::Piano, ts(WEEK))
        .unwrap()
        .is_none());
}

#[test]
fn blank_notes_skipped() {
    let mut conn = open_in_memory().unwrap();
    let a = piece(&conn, "Alpha");
    backdated_focus(&conn, std::slice::from_ref(&a));
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        10,
        &[&a],
        Some("older real\nsecond line"),
    );
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-03T10:00:00+00:00",
        10,
        &[&a],
        Some("   "),
    );
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items[0].last_note.as_deref(), Some("older real"));
    assert_eq!(
        v.items[0].last_played.as_deref(),
        Some("2026-12-03T10:00:00+00:00")
    );
}

#[test]
fn other_instrument_ignored() {
    let mut conn = open_in_memory().unwrap();
    let a = get_or_create_tag(&conn, "Alpha", None, TagKind::Piece).unwrap();
    backdated_focus(&conn, std::slice::from_ref(&a));
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        10,
        &[&a],
        None,
    );
    play(
        &mut conn,
        Instrument::Piano,
        "2026-12-03T10:00:00+00:00",
        60,
        &[&a],
        Some("piano note"),
    );
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items[0].seconds_in_focus, 600.0);
    assert_eq!(v.items[0].last_note, None);
    assert_eq!(v.week_focus_seconds, 600.0);
}

#[test]
fn time_before_focus_start_excluded() {
    let mut conn = open_in_memory().unwrap();
    let a = piece(&conn, "Alpha");
    backdated_focus(&conn, std::slice::from_ref(&a));
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-11-20T10:00:00+00:00",
        30,
        &[&a],
        None,
    );
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items[0].seconds_in_focus, 0.0);
    assert_eq!(
        v.items[0].last_played.as_deref(),
        Some("2026-11-20T10:00:00+00:00")
    );
}

#[test]
fn focus_totals_counts_removed_items() {
    let mut conn = open_in_memory().unwrap();
    let (a, b) = (piece(&conn, "Alpha"), piece(&conn, "Beta"));
    let id = backdated_focus(&conn, &[a.clone(), b.clone()]);
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        10,
        &[&a],
        None,
    );
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T11:00:00+00:00",
        20,
        &[&b],
        None,
    );
    set_focus_items(&mut conn, &id, std::slice::from_ref(&a)).unwrap();
    conn.execute(
        "UPDATE focus_items SET removed_at = '2026-12-03T00:00:00+00:00' WHERE tag_id = ?1",
        [&b],
    )
    .unwrap();
    // Played after removal: not counted.
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-04T10:00:00+00:00",
        40,
        &[&b],
        None,
    );
    assert_eq!(focus_totals(&conn, &id).unwrap(), 1800.0);
}

fn technique(conn: &Connection, name: &str) -> String {
    get_or_create_tag(conn, name, G, TagKind::Technique).unwrap()
}

#[test]
fn totals_count_a_segment_once_when_two_items_listed() {
    let mut conn = open_in_memory().unwrap();
    let (a, t) = (piece(&conn, "Alpha"), technique(&conn, "Alternate picking"));
    let id = backdated_focus(&conn, &[a.clone(), t.clone()]);
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        20,
        &[&a, &t],
        None,
    );
    assert_eq!(focus_totals(&conn, &id).unwrap(), 1200.0);
}

#[test]
fn totals_count_full_segment_with_unlisted_piece() {
    let mut conn = open_in_memory().unwrap();
    let (a, c) = (piece(&conn, "Alpha"), piece(&conn, "Gamma"));
    let id = backdated_focus(&conn, std::slice::from_ref(&a));
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        30,
        &[&a, &c],
        None,
    );
    assert_eq!(focus_totals(&conn, &id).unwrap(), 1800.0);
}

#[test]
fn totals_exclude_segment_before_item_added() {
    let mut conn = open_in_memory().unwrap();
    let a = piece(&conn, "Alpha");
    let id = backdated_focus(&conn, std::slice::from_ref(&a));
    conn.execute(
        "UPDATE focus_items SET added_at = '2026-12-03T00:00:00+00:00' WHERE focus_id = ?1",
        [&id],
    )
    .unwrap();
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        30,
        &[&a],
        None,
    );
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-03T00:00:00+00:00",
        10,
        &[&a],
        None,
    );
    // Starting exactly at added_at counts; before it does not.
    assert_eq!(focus_totals(&conn, &id).unwrap(), 600.0);
}

#[test]
fn totals_exclude_segment_at_or_after_removal() {
    let mut conn = open_in_memory().unwrap();
    let a = piece(&conn, "Alpha");
    let id = backdated_focus(&conn, std::slice::from_ref(&a));
    conn.execute(
        "UPDATE focus_items SET removed_at = '2026-12-03T10:00:00+00:00' WHERE focus_id = ?1",
        [&id],
    )
    .unwrap();
    for (start, min) in [
        ("2026-12-03T09:00:00+00:00", 10),
        ("2026-12-03T10:00:00+00:00", 20),
        ("2026-12-03T11:00:00+00:00", 40),
    ] {
        play(&mut conn, Instrument::Guitar, start, min, &[&a], None);
    }
    // Only the segment that started before removal counts.
    assert_eq!(focus_totals(&conn, &id).unwrap(), 600.0);
}

#[test]
fn readding_an_item_starts_a_new_listed_window() {
    // focus_items has one row per (focus, tag). Re-adding a removed tag resets
    // that row: added_at becomes now and removed_at clears, so only the latest
    // listing counts. Earlier listed time and the gap are both forgotten.
    let mut conn = open_in_memory().unwrap();
    let (a, b) = (piece(&conn, "Alpha"), piece(&conn, "Beta"));
    let id = backdated_focus(&conn, &[a.clone(), b.clone()]);
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-02T10:00:00+00:00",
        30,
        &[&b],
        None,
    );
    let added = |conn: &Connection, tag: &str| -> String {
        conn.query_row(
            "SELECT added_at FROM focus_items WHERE focus_id = ?1 AND tag_id = ?2",
            [&id, &tag.to_string()],
            |r| r.get(0),
        )
        .unwrap()
    };
    // Keeping A listed while reordering does not touch its added_at.
    set_focus_items(&mut conn, &id, std::slice::from_ref(&a)).unwrap();
    assert_eq!(added(&conn, &a), "2026-12-01T00:00:00+00:00");
    // Re-adding B starts a fresh window, so the old 30 minutes drop out.
    set_focus_items(&mut conn, &id, &[a.clone(), b.clone()]).unwrap();
    assert_ne!(added(&conn, &b), "2026-12-01T00:00:00+00:00");
    assert_eq!(focus_totals(&conn, &id).unwrap(), 0.0);
}

const NOW: &str = "2026-12-14T12:00:00+00:00";

/// `n` one-minute sessions, the last one at `last`, earlier ones a day apart before it.
fn play_n(conn: &mut Connection, inst: Instrument, tag: &String, n: i64, last: &str) {
    for i in 0..n {
        let start = ts(last) - chrono::Duration::days(i);
        play(conn, inst, &start.to_rfc3339(), 1, &[tag], None);
    }
}

fn rusty_names(conn: &Connection) -> Vec<String> {
    nudges(conn, Instrument::Guitar, ts(NOW))
        .unwrap()
        .rusty
        .into_iter()
        .map(|r| r.name)
        .collect()
}

#[test]
fn rusty_needs_ten_sessions_and_thirty_days() {
    let mut conn = open_in_memory().unwrap();
    let nine = piece(&conn, "Nine");
    let old = piece(&conn, "Old");
    let recent = piece(&conn, "Recent");
    play_n(
        &mut conn,
        Instrument::Guitar,
        &nine,
        9,
        "2026-11-13T10:00:00+00:00",
    );
    play_n(
        &mut conn,
        Instrument::Guitar,
        &old,
        10,
        "2026-11-13T10:00:00+00:00",
    );
    play_n(
        &mut conn,
        Instrument::Guitar,
        &recent,
        10,
        "2026-11-15T10:00:00+00:00",
    );
    let n = nudges(&conn, Instrument::Guitar, ts(NOW)).unwrap();
    assert_eq!(n.rusty.len(), 1);
    assert_eq!(n.rusty[0].name, "Old");
    assert_eq!(n.rusty[0].tag_id, old);
    assert_eq!(n.rusty[0].sessions, 10);
    assert_eq!(n.rusty[0].last_played, "2026-11-13T10:00:00+00:00");
}

#[test]
fn rusty_compares_instants_not_strings() {
    let mut conn = open_in_memory().unwrap();
    let t = piece(&conn, "Offset");
    // 2026-11-14T13:00-05:00 is 18:00Z, i.e. 29.75 days before NOW: not rusty.
    play_n(
        &mut conn,
        Instrument::Guitar,
        &t,
        10,
        "2026-11-14T13:00:00-05:00",
    );
    assert!(rusty_names(&conn).is_empty());
}

#[test]
fn rusty_top_three_by_sessions() {
    let mut conn = open_in_memory().unwrap();
    for (name, n) in [("D", 10), ("B", 12), ("A", 12), ("C", 15), ("E", 11)] {
        let t = piece(&conn, name);
        play_n(
            &mut conn,
            Instrument::Guitar,
            &t,
            n,
            "2026-10-01T10:00:00+00:00",
        );
    }
    assert_eq!(rusty_names(&conn), vec!["C", "A", "B"]);
}

#[test]
fn rusty_excludes_focus_items_archived_and_other_instrument() {
    let mut conn = open_in_memory().unwrap();
    let f = piece(&conn, "InFocus");
    let arch = piece(&conn, "Archived");
    let po = piece(&conn, "PracticeOnly");
    let pno =
        get_or_create_tag(&conn, "PianoThing", Some(Instrument::Piano), TagKind::Piece).unwrap();
    let keep = piece(&conn, "Keep");
    for t in [&f, &arch, &po, &keep] {
        play_n(
            &mut conn,
            Instrument::Guitar,
            t,
            10,
            "2026-10-01T10:00:00+00:00",
        );
    }
    play_n(
        &mut conn,
        Instrument::Piano,
        &pno,
        10,
        "2026-10-01T10:00:00+00:00",
    );
    conn.execute("UPDATE tags SET archived = 1 WHERE id = ?1", [&arch])
        .unwrap();
    conn.execute("UPDATE tags SET practice_only = 1 WHERE id = ?1", [&po])
        .unwrap();
    create_focus(&conn, "F", G, std::slice::from_ref(&f)).unwrap();
    assert_eq!(rusty_names(&conn), vec!["Keep"]);
}

#[test]
fn rusty_counts_only_sessions_on_that_instrument() {
    let mut conn = open_in_memory().unwrap();
    let both = get_or_create_tag(&conn, "Both", None, TagKind::Technique).unwrap();
    play_n(
        &mut conn,
        Instrument::Guitar,
        &both,
        6,
        "2026-10-01T10:00:00+00:00",
    );
    play_n(
        &mut conn,
        Instrument::Piano,
        &both,
        6,
        "2026-10-01T10:00:00+00:00",
    );
    assert!(rusty_names(&conn).is_empty());
}

#[test]
fn idle_piano_after_thirty_days() {
    let mut conn = open_in_memory().unwrap();
    let p = piece(&conn, "P");
    play(
        &mut conn,
        Instrument::Guitar,
        "2026-12-13T10:00:00+00:00",
        1,
        &[&p],
        None,
    );
    play(
        &mut conn,
        Instrument::Piano,
        "2026-11-13T10:00:00+00:00",
        1,
        &[&p],
        None,
    );
    let n = nudges(&conn, Instrument::Guitar, ts(NOW)).unwrap();
    assert_eq!(
        n.idle_instruments,
        vec![(
            Instrument::Piano,
            Some("2026-11-13T10:00:00+00:00".to_string())
        )]
    );
    // 29 days ago: not idle.
    let mut conn = open_in_memory().unwrap();
    let p = piece(&conn, "P");
    play(
        &mut conn,
        Instrument::Piano,
        "2026-11-15T10:00:00+00:00",
        1,
        &[&p],
        None,
    );
    let n = nudges(&conn, Instrument::Guitar, ts(NOW)).unwrap();
    assert!(n.idle_instruments.is_empty());
}

#[test]
fn never_played_instrument_not_idle() {
    let conn = open_in_memory().unwrap();
    let n = nudges(&conn, Instrument::Guitar, ts(NOW)).unwrap();
    assert!(n.idle_instruments.is_empty());
}

#[test]
fn deleting_never_played_focus_tag_drops_it_from_the_focus() {
    let conn = open_in_memory().unwrap();
    let (a, b) = (piece(&conn, "Alpha"), piece(&conn, "Beta"));
    backdated_focus(&conn, &[a.clone(), b.clone()]);
    assert!(!delete_or_archive(&conn, &a).unwrap());
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![b.clone()]);
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items.len(), 1);
    assert_eq!(v.items[0].tag_id, b);
}

#[test]
fn focus_view_skips_archived_tags() {
    let conn = open_in_memory().unwrap();
    let (a, b) = (piece(&conn, "Alpha"), piece(&conn, "Beta"));
    backdated_focus(&conn, &[a.clone(), b.clone()]);
    practice_core::tags::set_archived(&conn, &a, true).unwrap();
    let v = focus_view(&conn, Instrument::Guitar, ts(WEEK))
        .unwrap()
        .unwrap();
    assert_eq!(v.items.len(), 1);
    assert_eq!(v.items[0].tag_id, b);
}

#[test]
fn create_focus_is_atomic() {
    let conn = open_in_memory().unwrap();
    let a = piece(&conn, "Alpha");
    assert!(create_focus(&conn, "F", G, &[a.clone(), "no-such-tag".into()]).is_err());
    assert!(active_focus(&conn, Instrument::Guitar).unwrap().is_none());
    create_focus(&conn, "F", G, &[a]).unwrap();
}

#[test]
fn merge_into_kept_tag_removed_from_focus_reactivates_it() {
    let mut conn = open_in_memory().unwrap();
    let (x, y, z) = (piece(&conn, "Ex"), piece(&conn, "Why"), piece(&conn, "Zed"));
    let id = create_focus(&conn, "F", G, &[y.clone(), x.clone(), z.clone()]).unwrap();
    // y leaves the focus (removed row), x stays.
    set_focus_items(&mut conn, &id, &[x.clone(), z.clone()]).unwrap();
    merge_tags(&mut conn, &y, &x).unwrap();
    let f = active_focus(&conn, Instrument::Guitar).unwrap().unwrap();
    assert_eq!(f.item_ids, vec![y, z]);
}

#[test]
fn hidden_rusty_tags_drop_off_and_the_next_one_fills_in() {
    let mut conn = open_in_memory().unwrap();
    for (name, n) in [("Review", 20), ("A", 14), ("B", 12), ("C", 11)] {
        let t = piece(&conn, name);
        play_n(
            &mut conn,
            Instrument::Guitar,
            &t,
            n,
            "2026-10-01T10:00:00+00:00",
        );
    }
    assert_eq!(rusty_names(&conn), vec!["Review", "A", "B"]);

    let review = get_or_create_tag(&conn, "Review", G, TagKind::Piece).unwrap();
    hide_rusty(&conn, &review, None).unwrap();
    assert_eq!(rusty_names(&conn), vec!["A", "B", "C"]);
    let n = nudges(&conn, Instrument::Guitar, ts(NOW)).unwrap();
    assert_eq!(n.hidden.len(), 1);
    assert_eq!(n.hidden[0].name, "Review");
    assert_eq!(n.hidden[0].until, None);

    unhide_rusty(&conn, &review).unwrap();
    assert_eq!(rusty_names(&conn), vec!["Review", "A", "B"]);
}

#[test]
fn snoozed_rusty_tags_come_back_when_the_snooze_ends() {
    let mut conn = open_in_memory().unwrap();
    let a = piece(&conn, "A");
    play_n(
        &mut conn,
        Instrument::Guitar,
        &a,
        10,
        "2026-10-01T10:00:00+00:00",
    );
    hide_rusty(&conn, &a, Some(ts("2027-01-13T12:00:00+00:00"))).unwrap();
    assert!(rusty_names(&conn).is_empty());
    let later = nudges(&conn, Instrument::Guitar, ts("2027-01-14T12:00:00+00:00")).unwrap();
    assert_eq!(later.rusty.len(), 1);
    assert!(later.hidden.is_empty());
}
