//! Import of Andante CSV exports.
//!
//! Andante exports one CSV per instrument with the columns
//! `Title, Duration, Start Date, End Date, Mood, Focus, Notes`.
//! Duration is in minutes and dates are `YYYY-MM-DD HH:MM` local time without
//! a zone. Mood and Focus are ignored. Each row becomes a session with one
//! segment tagged with the (possibly merged) title.

use crate::db::{new_id, now, Error, Result};
use crate::normalize::{loose_key, normalize_name};
use crate::sessions::{insert_session, NewSegment, NewSession};
use crate::tags::{get_or_create_tag, TagKind};
use crate::Instrument;
use chrono::{DateTime, Duration, FixedOffset, Local, NaiveDateTime, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

#[derive(Debug, Clone, PartialEq)]
pub struct AndanteRow {
    pub title: String,
    pub duration_minutes: i64,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub notes: Option<String>,
}

const DATE_FMT: &str = "%Y-%m-%d %H:%M";

/// Parse an Andante CSV export.
pub fn parse_csv<R: Read>(reader: R) -> Result<Vec<AndanteRow>> {
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::Fields)
        .from_reader(reader);
    let headers = rdr.headers()?.clone();
    let col = |name: &str| -> Result<usize> {
        headers
            .iter()
            .position(|h| h.trim_start_matches('\u{feff}') == name)
            .ok_or_else(|| Error::Invalid(format!("missing column: {name}")))
    };
    let (ti, di, si, ei, ni) = (
        col("Title")?,
        col("Duration")?,
        col("Start Date")?,
        col("End Date")?,
        col("Notes")?,
    );
    let mut rows = Vec::new();
    for (line, rec) in rdr.records().enumerate() {
        let rec = rec?;
        let bad = |what: &str| Error::Invalid(format!("row {}: bad {what}", line + 2));
        let title = rec.get(ti).unwrap_or("").trim().to_string();
        let duration_minutes: i64 = rec
            .get(di)
            .unwrap_or("")
            .parse()
            .map_err(|_| bad("Duration"))?;
        let start = NaiveDateTime::parse_from_str(rec.get(si).unwrap_or(""), DATE_FMT)
            .map_err(|_| bad("Start Date"))?;
        let end = NaiveDateTime::parse_from_str(rec.get(ei).unwrap_or(""), DATE_FMT)
            .map_err(|_| bad("End Date"))?;
        let notes = rec
            .get(ni)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        rows.push(AndanteRow {
            title,
            duration_minutes,
            start,
            end,
            notes,
        });
    }
    Ok(rows)
}

/// Why two titles were suggested for merging.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "type", content = "similarity", rename_all = "snake_case")]
pub enum MergeReason {
    /// Same apart from case, spacing, quotes or punctuation.
    SameName,
    /// Similar spelling (Jaro-Winkler similarity, 0..1).
    SimilarSpelling(f64),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MergeSuggestion {
    /// The title to keep: the most used spelling.
    pub keep: String,
    pub merge: String,
    pub reason: MergeReason,
    pub keep_sessions: usize,
    pub merge_sessions: usize,
}

/// Similarity at or above which differently spelled titles are suggested.
pub const SIMILARITY_THRESHOLD: f64 = 0.93;

/// Suggest merges between near-duplicate titles. Suggestions are for review;
/// nothing is merged until the caller passes accepted ones to [`import`].
pub fn suggest_merges(rows: &[AndanteRow]) -> Vec<MergeSuggestion> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for r in rows {
        if !r.title.is_empty() {
            *counts.entry(r.title.as_str()).or_default() += 1;
        }
    }
    let titles: Vec<(&str, usize)> = counts.into_iter().collect();
    let mut out = Vec::new();
    for i in 0..titles.len() {
        for j in (i + 1)..titles.len() {
            let (a, ca) = titles[i];
            let (b, cb) = titles[j];
            let (ka, kb) = (loose_key(a), loose_key(b));
            let reason = if ka == kb {
                Some(MergeReason::SameName)
            } else {
                let sim = strsim::jaro_winkler(&ka, &kb);
                // Short titles ("e blues" vs "a blues") are too easy to confuse.
                (sim >= SIMILARITY_THRESHOLD && ka.len().min(kb.len()) >= 6)
                    .then_some(MergeReason::SimilarSpelling(sim))
            };
            if let Some(reason) = reason {
                let (keep, kc, merge, mc) = if ca >= cb {
                    (a, ca, b, cb)
                } else {
                    (b, cb, a, ca)
                };
                out.push(MergeSuggestion {
                    keep: keep.to_string(),
                    merge: merge.to_string(),
                    reason,
                    keep_sessions: kc,
                    merge_sessions: mc,
                });
            }
        }
    }
    out.sort_by_key(|x| x.keep.to_lowercase());
    out
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ImportReport {
    pub rows: usize,
    pub minutes: i64,
    pub inserted: usize,
    pub already_imported: usize,
    pub untitled: usize,
    pub merges_applied: usize,
}

fn to_local(naive: NaiveDateTime) -> DateTime<FixedOffset> {
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(t) => t.fixed_offset(),
        chrono::LocalResult::Ambiguous(t, _) => t.fixed_offset(),
        // In a DST gap: the wall-clock time doesn't exist, shift by an hour.
        chrono::LocalResult::None => Local
            .from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
            .expect("valid after DST gap")
            .fixed_offset(),
    }
}

/// Resolve a title through accepted merges (following chains a -> b -> c).
fn resolve<'a>(title: &'a str, merges: &'a HashMap<String, String>) -> &'a str {
    let mut cur = title;
    for _ in 0..16 {
        match merges.get(cur) {
            Some(next) if next != cur => cur = next,
            _ => break,
        }
    }
    cur
}

/// Import parsed rows. `merges` maps a title to the title it should be merged
/// into (accepted suggestions). Re-importing the same file inserts nothing.
pub fn import(
    conn: &mut Connection,
    instrument: Instrument,
    file_name: &str,
    rows: &[AndanteRow],
    merges: &HashMap<String, String>,
) -> Result<ImportReport> {
    let tx = conn.transaction()?;
    let mut report = ImportReport {
        rows: rows.len(),
        ..Default::default()
    };
    let mut seen_keys: HashMap<String, usize> = HashMap::new();
    for row in rows {
        report.minutes += row.duration_minutes;
        // Rows that are identical in every field get an occurrence suffix so
        // both are kept and the import stays idempotent.
        let base = format!(
            "andante|{}|{}|{}|{}|{}",
            instrument.as_str(),
            row.start.format(DATE_FMT),
            row.end.format(DATE_FMT),
            row.duration_minutes,
            normalize_name(&row.title)
        );
        let n = seen_keys.entry(base.clone()).or_default();
        *n += 1;
        let key = if *n == 1 { base } else { format!("{base}|{n}") };
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM sessions WHERE import_key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            report.already_imported += 1;
            continue;
        }
        let title = resolve(&row.title, merges);
        if title != row.title {
            report.merges_applied += 1;
        }
        let tag_ids = if title.trim().is_empty() {
            report.untitled += 1;
            vec![]
        } else {
            vec![get_or_create_tag(
                &tx,
                title,
                Some(instrument),
                TagKind::Piece,
            )?]
        };
        let start = to_local(row.start);
        let end = to_local(row.end).max(start);
        let session = NewSession {
            instrument,
            notes: row.notes.clone(),
            segments: vec![NewSegment {
                started_at: start,
                ended_at: end,
                duration_seconds: row.duration_minutes * 60,
                tag_ids,
                notes: None,
                metronome_used: false,
                bpm: None,
            }],
        };
        insert_session(&tx, &session, "andante-import", Some(&key))?;
        report.inserted += 1;
    }
    tx.execute(
        "INSERT INTO import_runs (id, file_name, instrument, row_count, minutes, inserted, merges_applied, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            new_id(),
            file_name,
            instrument.as_str(),
            report.rows as i64,
            report.minutes,
            report.inserted as i64,
            report.merges_applied as i64,
            now()
        ],
    )?;
    tx.commit()?;
    Ok(report)
}
