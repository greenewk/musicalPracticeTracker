//! Creating sessions and their segments.

use crate::db::{new_id, now, Error, Result};
use crate::Instrument;
use chrono::{DateTime, FixedOffset};
use rusqlite::{params, Connection};

/// One segment to record. Tags are tag ids.
#[derive(Debug, Clone)]
pub struct NewSegment {
    pub started_at: DateTime<FixedOffset>,
    pub ended_at: DateTime<FixedOffset>,
    /// Active practice time. Can be less than ended_at - started_at when paused.
    pub duration_seconds: i64,
    pub tag_ids: Vec<String>,
    pub notes: Option<String>,
    pub metronome_used: bool,
    pub bpm: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewSession {
    pub instrument: Instrument,
    pub notes: Option<String>,
    pub segments: Vec<NewSegment>,
}

/// Insert a session and its segments in one transaction. Returns the session id.
pub fn add_session(conn: &mut Connection, session: &NewSession) -> Result<String> {
    let tx = conn.transaction()?;
    let id = insert_session(&tx, session, "app", None)?;
    tx.commit()?;
    Ok(id)
}

pub(crate) fn insert_session(
    conn: &Connection,
    session: &NewSession,
    source: &str,
    import_key: Option<&str>,
) -> Result<String> {
    if session.segments.is_empty() {
        return Err(Error::Invalid(
            "a session needs at least one segment".into(),
        ));
    }
    let started = session.segments.iter().map(|s| s.started_at).min().unwrap();
    let ended = session.segments.iter().map(|s| s.ended_at).max().unwrap();
    let id = new_id();
    let now = now();
    conn.execute(
        "INSERT INTO sessions (id, instrument, started_at, ended_at, notes, source, import_key, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            id,
            session.instrument.as_str(),
            started.to_rfc3339(),
            ended.to_rfc3339(),
            session.notes,
            source,
            import_key,
            now
        ],
    )?;
    for seg in &session.segments {
        if seg.ended_at < seg.started_at || seg.duration_seconds < 0 {
            return Err(Error::Invalid("segment ends before it starts".into()));
        }
        let seg_id = new_id();
        conn.execute(
            "INSERT INTO segments (id, session_id, started_at, ended_at, duration_seconds, notes, metronome_used, bpm, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                seg_id,
                id,
                seg.started_at.to_rfc3339(),
                seg.ended_at.to_rfc3339(),
                seg.duration_seconds,
                seg.notes,
                seg.metronome_used,
                seg.bpm,
                now
            ],
        )?;
        for tag_id in &seg.tag_ids {
            conn.execute(
                "INSERT OR IGNORE INTO segment_tags (segment_id, tag_id) VALUES (?1, ?2)",
                params![seg_id, tag_id],
            )?;
        }
    }
    Ok(id)
}
