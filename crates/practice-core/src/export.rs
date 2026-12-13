//! Exports so the data is never locked in: CSV (one row per segment) and JSON.

use crate::db::Result;
use crate::journal::{self, JournalQuery};
use rusqlite::Connection;
use std::io::Write;

/// One row per segment, newest first.
pub fn csv<W: Write>(conn: &Connection, out: W) -> Result<usize> {
    let sessions = journal::sessions(
        conn,
        &JournalQuery {
            limit: i64::MAX,
            ..Default::default()
        },
    )?;
    let mut w = csv::Writer::from_writer(out);
    w.write_record([
        "session_id",
        "instrument",
        "segment_start",
        "segment_end",
        "minutes",
        "tags",
        "metronome",
        "bpm",
        "segment_notes",
        "session_notes",
        "source",
    ])?;
    let mut n = 0;
    for s in &sessions {
        for g in &s.segments {
            let tags = g
                .tags
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            w.write_record([
                s.id.as_str(),
                &s.instrument,
                &g.started_at,
                &g.ended_at,
                &format!("{:.2}", g.duration_seconds as f64 / 60.0),
                &tags,
                if g.metronome_used { "yes" } else { "no" },
                &g.bpm.map(|b| b.to_string()).unwrap_or_default(),
                g.notes.as_deref().unwrap_or(""),
                s.notes.as_deref().unwrap_or(""),
                &s.source,
            ])?;
            n += 1;
        }
    }
    w.flush()
        .map_err(|e| crate::Error::Invalid(e.to_string()))?;
    Ok(n)
}

/// Everything as JSON: sessions with segments, tags with attribute values, attributes.
pub fn json<W: Write>(conn: &Connection, out: W) -> Result<()> {
    let doc = serde_json::json!({
        "format": "practice-tracker-export",
        "version": 1,
        "sessions": journal::sessions(conn, &JournalQuery { limit: i64::MAX, ..Default::default() })?,
        "tags": journal::tags(conn, None, true)?,
        "attributes": journal::attributes(conn)?,
    });
    serde_json::to_writer_pretty(out, &doc).map_err(|e| crate::Error::Invalid(e.to_string()))?;
    Ok(())
}
