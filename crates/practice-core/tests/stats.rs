use chrono::{DateTime, FixedOffset};
use practice_core::sessions::{add_session, NewSegment, NewSession};
use practice_core::stats::{by_attribute, by_tag, Filter, NOT_SET, UNTAGGED};
use practice_core::tags::{add_tag_value, get_or_create_tag, override_segment_value, TagKind};
use practice_core::{open_in_memory, Instrument};

fn t(s: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(s).unwrap()
}

fn seg(start: &str, minutes: i64, tags: Vec<String>) -> NewSegment {
    let st = t(start);
    NewSegment {
        started_at: st,
        ended_at: st + chrono::Duration::minutes(minutes),
        duration_seconds: minutes * 60,
        tag_ids: tags,
        notes: None,
        metronome_used: false,
        bpm: None,
    }
}

fn get(totals: &[practice_core::stats::Total], label: &str) -> f64 {
    totals
        .iter()
        .find(|x| x.label == label)
        .map(|x| x.seconds / 60.0)
        .unwrap_or(0.0)
}

#[test]
fn medley_splits_evenly_and_attributes_sum_to_total() {
    let mut conn = open_in_memory().unwrap();
    let g = Some(Instrument::Guitar);
    let hes = get_or_create_tag(&conn, "Hesitation Blues", g, TagKind::Piece).unwrap();
    let coc = get_or_create_tag(&conn, "Cocaine Blues", g, TagKind::Piece).unwrap();
    let delia = get_or_create_tag(&conn, "Delia", g, TagKind::Piece).unwrap();
    let slide = get_or_create_tag(&conn, "Slide", g, TagKind::Technique).unwrap();
    add_tag_value(&conn, &hes, "Artist", "Rev. Gary Davis").unwrap();
    add_tag_value(&conn, &hes, "Key", "C").unwrap();
    add_tag_value(&conn, &coc, "Artist", "Rev. Gary Davis").unwrap();
    add_tag_value(&conn, &coc, "Key", "C").unwrap();
    add_tag_value(&conn, &delia, "Artist", "Blind Willie McTell").unwrap();
    add_tag_value(&conn, &delia, "Key", "G").unwrap();

    // 20-minute medley of two pieces plus a technique overlay.
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg(
                "2026-03-01T09:00:00-05:00",
                20,
                vec![hes.clone(), delia.clone(), slide.clone()],
            )],
        },
    )
    .unwrap();
    // Focused session with two segments, the second played in G this time.
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![
                seg("2026-03-02T09:00:00-05:00", 30, vec![coc.clone()]),
                seg("2026-03-02T09:30:00-05:00", 10, vec![coc.clone()]),
            ],
        },
    )
    .unwrap();
    let second: String = conn
        .query_row(
            "SELECT id FROM segments WHERE started_at LIKE '2026-03-02T09:30%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    override_segment_value(&conn, &second, "Key", "G").unwrap();
    // Untagged time, and a segment from 2025 outside the range.
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg("2026-03-03T09:00:00-05:00", 5, vec![])],
        },
    )
    .unwrap();
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg("2025-12-31T09:00:00-05:00", 99, vec![hes.clone()])],
        },
    )
    .unwrap();

    let f = Filter {
        instrument: None,
        from: Some(t("2026-01-01T00:00:00-05:00")),
        to: Some(t("2027-01-01T00:00:00-05:00")),
    };

    let tags = by_tag(&conn, &f).unwrap();
    assert_eq!(get(&tags, "Hesitation Blues"), 10.0);
    assert_eq!(get(&tags, "Delia"), 10.0);
    assert_eq!(
        get(&tags, "Slide"),
        20.0,
        "technique overlay gets full segment time"
    );
    assert_eq!(get(&tags, "Cocaine Blues"), 40.0);
    assert_eq!(get(&tags, UNTAGGED), 5.0);

    let artists = by_attribute(&conn, "Artist", &f).unwrap();
    assert_eq!(get(&artists, "Rev. Gary Davis"), 50.0);
    assert_eq!(get(&artists, "Blind Willie McTell"), 10.0);
    assert_eq!(get(&artists, NOT_SET), 5.0);
    let share: f64 = artists.iter().map(|x| x.share).sum();
    assert!((share - 1.0).abs() < 1e-9, "shares sum to 100%");

    let keys = by_attribute(&conn, "Key", &f).unwrap();
    assert_eq!(get(&keys, "C"), 40.0); // 10 Hesitation + 30 Cocaine
    assert_eq!(get(&keys, "G"), 20.0); // 10 Delia + 10 Cocaine override
}

#[test]
fn merge_moves_segments_and_values() {
    let mut conn = open_in_memory().unwrap();
    let g = Some(Instrument::Guitar);
    let a = get_or_create_tag(&conn, "Maggie May", g, TagKind::Piece).unwrap();
    let b = get_or_create_tag(&conn, "Maggie Mae", g, TagKind::Piece).unwrap();
    add_tag_value(&conn, &b, "Artist", "Rod Stewart").unwrap();
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg("2026-03-01T09:00:00Z", 10, vec![a.clone()])],
        },
    )
    .unwrap();
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg("2026-03-02T09:00:00Z", 15, vec![b.clone()])],
        },
    )
    .unwrap();
    practice_core::tags::merge_tags(&mut conn, &a, &b).unwrap();
    let tags = by_tag(&conn, &Filter::default()).unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(get(&tags, "Maggie May"), 25.0);
    let artists = by_attribute(&conn, "Artist", &Filter::default()).unwrap();
    assert_eq!(get(&artists, "Rod Stewart"), 25.0);
}

#[test]
fn journal_and_exports() {
    let mut conn = open_in_memory().unwrap();
    let g = Some(Instrument::Guitar);
    let hes = get_or_create_tag(&conn, "Hesitation Blues", g, TagKind::Piece).unwrap();
    let slide = get_or_create_tag(&conn, "Slide", g, TagKind::Technique).unwrap();
    add_tag_value(&conn, &hes, "Artist", "Rev. Gary Davis").unwrap();
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: Some("felt good".into()),
            segments: vec![
                seg("2026-03-01T09:00:00Z", 10, vec![hes.clone(), slide.clone()]),
                seg("2026-03-01T09:10:00Z", 5, vec![]),
            ],
        },
    )
    .unwrap();
    add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Piano,
            notes: None,
            segments: vec![seg("2026-03-02T09:00:00Z", 20, vec![])],
        },
    )
    .unwrap();

    use practice_core::journal::{sessions, tags, JournalQuery};
    let all = sessions(&conn, &JournalQuery::default()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].instrument, "piano", "newest first");
    let guitar = sessions(
        &conn,
        &JournalQuery {
            instrument: g,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(guitar[0].duration_seconds, 15 * 60);
    assert_eq!(
        guitar[0].segments[0].tags[0].name, "Hesitation Blues",
        "pieces listed before techniques"
    );
    let found = sessions(
        &conn,
        &JournalQuery {
            search: Some("hesitation".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    let by_tag = sessions(
        &conn,
        &JournalQuery {
            tag_id: Some(slide.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(by_tag.len(), 1);

    let t = tags(&conn, g, false).unwrap();
    let h = t.iter().find(|x| x.name == "Hesitation Blues").unwrap();
    assert_eq!((h.sessions, h.seconds), (1, 600));
    assert_eq!(h.values[0].value, "Rev. Gary Davis");

    let mut buf = Vec::new();
    assert_eq!(practice_core::export::csv(&conn, &mut buf).unwrap(), 3);
    let text = String::from_utf8(buf).unwrap();
    assert!(text.contains("Hesitation Blues; Slide"));
    let mut jbuf = Vec::new();
    practice_core::export::json(&conn, &mut jbuf).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&jbuf).unwrap();
    assert_eq!(v["sessions"].as_array().unwrap().len(), 2);
}

#[test]
fn edit_and_delete_session() {
    let mut conn = open_in_memory().unwrap();
    let id = add_session(
        &mut conn,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: None,
            segments: vec![seg("2026-03-01T09:00:00Z", 10, vec![])],
        },
    )
    .unwrap();
    let tag = get_or_create_tag(&conn, "Delia", Some(Instrument::Guitar), TagKind::Piece).unwrap();
    practice_core::sessions::replace_session(
        &mut conn,
        &id,
        &NewSession {
            instrument: Instrument::Guitar,
            notes: Some("fixed".into()),
            segments: vec![
                seg("2026-03-01T09:00:00Z", 6, vec![tag.clone()]),
                seg("2026-03-01T09:06:00Z", 4, vec![]),
            ],
        },
    )
    .unwrap();
    let s = practice_core::journal::sessions(&conn, &Default::default()).unwrap();
    assert_eq!(
        (s.len(), s[0].id.as_str(), s[0].segments.len()),
        (1, id.as_str(), 2)
    );
    practice_core::sessions::delete_session(&conn, &id).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0, "segments cascade");
}

#[test]
fn summary_counts_time_sessions_and_days() {
    use practice_core::stats::summary;
    let mut conn = open_in_memory().unwrap();
    let a =
        get_or_create_tag(&conn, "Slow Drag", Some(Instrument::Guitar), TagKind::Piece).unwrap();
    let new = |start: &str, mins: Vec<i64>| NewSession {
        instrument: Instrument::Guitar,
        notes: None,
        segments: mins
            .iter()
            .scan(t(start), |at, m| {
                let s = NewSegment {
                    started_at: *at,
                    ..seg(start, *m, vec![a.clone()])
                };
                *at += chrono::Duration::minutes(*m);
                Some(NewSegment { ended_at: *at, ..s })
            })
            .collect(),
    };
    add_session(&mut conn, &new("2026-03-01T09:00:00-05:00", vec![10, 20])).unwrap();
    add_session(&mut conn, &new("2026-03-01T15:00:00-05:00", vec![30])).unwrap();
    add_session(&mut conn, &new("2026-03-02T09:00:00-05:00", vec![15])).unwrap();

    let all = summary(&conn, &Filter::default()).unwrap();
    assert_eq!(all.seconds, 75.0 * 60.0);
    assert_eq!(all.sessions, 3);
    assert_eq!(all.days, 2);

    let day2 = summary(
        &conn,
        &Filter {
            from: Some(t("2026-03-02T00:00:00-05:00")),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((day2.sessions, day2.days), (1, 1));
}
