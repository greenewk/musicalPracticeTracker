use practice_core::andante::{import, parse_csv, suggest_merges, MergeReason};
use practice_core::{open_in_memory, Instrument};
use std::collections::HashMap;
use std::fs::File;

fn sample() -> Vec<practice_core::andante::AndanteRow> {
    parse_csv(File::open("tests/fixtures/andante_sample.csv").unwrap()).unwrap()
}

#[test]
fn parses_rows_and_ignores_mood_focus() {
    let rows = sample();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows[0].title, "Hesitation Blues");
    assert_eq!(rows[0].duration_minutes, 51);
    assert_eq!(rows[2].notes.as_deref(), Some("sounds better"));
    assert_eq!(rows[0].notes, None);
}

#[test]
fn suggests_near_duplicates_but_not_different_keys() {
    let s = suggest_merges(&sample());
    let pairs: Vec<(String, String)> = s
        .iter()
        .map(|m| (m.keep.clone(), m.merge.clone()))
        .collect();
    // "CAGED " and "CAGED" are the same title once whitespace is trimmed on read.
    assert!(!pairs.iter().any(|(a, _)| a.contains("CAGED")));
    assert!(pairs
        .iter()
        .any(|(a, b)| a.starts_with("Jack") && b.starts_with("Jack")));
    let maggie = s
        .iter()
        .find(|m| m.keep.starts_with("Maggie"))
        .expect("Maggie May/Mae suggested");
    assert!(maggie.merge.starts_with("Maggie") && maggie.merge != maggie.keep);
    assert!(matches!(maggie.reason, MergeReason::SimilarSpelling(_)));
    // "E Blues" and "A Blues" are different pieces.
    assert!(!pairs.iter().any(|(a, b)| a.contains("Blues")
        && b.contains("Blues")
        && a != b
        && !a.starts_with("Hes")));
}

#[test]
fn import_totals_match_and_is_idempotent() {
    let rows = sample();
    let mut conn = open_in_memory().unwrap();
    let merges: HashMap<String, String> = suggest_merges(&rows)
        .into_iter()
        .map(|m| (m.merge, m.keep))
        .collect();

    let r = import(&mut conn, Instrument::Guitar, "sample.csv", &rows, &merges).unwrap();
    assert_eq!(r.rows, 11);
    assert_eq!(r.inserted, 11, "identical rows are both kept");
    assert_eq!(r.minutes, 335);
    assert_eq!(r.merges_applied, 2);

    let (sessions, seconds): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), SUM(duration_seconds) FROM segments",
            [],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )
        .unwrap();
    assert_eq!(sessions, 11);
    assert_eq!(seconds, 335 * 60);

    let tags: i64 = conn
        .query_row("SELECT COUNT(*) FROM tags", [], |x| x.get(0))
        .unwrap();
    // Hesitation, Maggie, CAGED, Jack, E Blues, A Blues, Practice (CAGED variants share one tag)
    assert_eq!(tags, 7);

    let again = import(&mut conn, Instrument::Guitar, "sample.csv", &rows, &merges).unwrap();
    assert_eq!(again.inserted, 0);
    assert_eq!(again.already_imported, 11);
}
