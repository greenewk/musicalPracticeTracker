//! Checks against Greene's real Andante exports. The files are personal data and
//! never committed; point these env vars at them to run:
//!   ANDANTE_GUITAR_CSV=... ANDANTE_PIANO_CSV=... cargo test --test real_exports -- --nocapture
use practice_core::andante::{import, parse_csv, suggest_merges};
use practice_core::stats::{by_tag, Filter};
use practice_core::{open_in_memory, Instrument};
use std::collections::HashMap;
use std::fs::File;

#[test]
fn real_exports_import_exactly() {
    let (Ok(g), Ok(p)) = (
        std::env::var("ANDANTE_GUITAR_CSV"),
        std::env::var("ANDANTE_PIANO_CSV"),
    ) else {
        eprintln!("skipped: ANDANTE_GUITAR_CSV / ANDANTE_PIANO_CSV not set");
        return;
    };
    let mut conn = open_in_memory().unwrap();
    let mut total_rows = 0;
    let mut total_minutes = 0;
    for (path, inst) in [(g, Instrument::Guitar), (p, Instrument::Piano)] {
        let rows = parse_csv(File::open(&path).unwrap()).unwrap();
        let suggestions = suggest_merges(&rows);
        eprintln!(
            "{}: {} rows, {} merge suggestions",
            inst.as_str(),
            rows.len(),
            suggestions.len()
        );
        for s in &suggestions {
            eprintln!(
                "  keep {:?} ({}) <- {:?} ({}) {:?}",
                s.keep, s.keep_sessions, s.merge, s.merge_sessions, s.reason
            );
        }
        let report = import(&mut conn, inst, &path, &rows, &HashMap::new()).unwrap();
        assert_eq!(report.inserted, rows.len());
        let again = import(&mut conn, inst, &path, &rows, &HashMap::new()).unwrap();
        assert_eq!(again.inserted, 0);
        total_rows += rows.len();
        total_minutes += report.minutes;
    }
    let (segs, secs): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), SUM(duration_seconds) FROM segments",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(segs as usize, total_rows);
    assert_eq!(secs, total_minutes * 60);
    let tagged: f64 = by_tag(&conn, &Filter::default())
        .unwrap()
        .iter()
        .map(|t| t.seconds)
        .sum();
    assert_eq!(tagged as i64, secs);
    eprintln!(
        "total: {total_rows} sessions, {:.1} hours",
        total_minutes as f64 / 60.0
    );
}
