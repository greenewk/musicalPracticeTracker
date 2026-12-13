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

pub fn delete_session(conn: &Connection, session_id: &str) -> Result<()> {
    conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
    Ok(())
}

/// Replace a session's contents (after editing it in the journal). The id,
/// source and import key are kept so re-imports still recognise it.
pub fn replace_session(
    conn: &mut Connection,
    session_id: &str,
    session: &NewSession,
) -> Result<()> {
    let tx = conn.transaction()?;
    let (source, import_key, created_at): (String, Option<String>, String) = tx.query_row(
        "SELECT source, import_key, created_at FROM sessions WHERE id = ?1",
        params![session_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    tx.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
    write_session(
        &tx,
        session_id,
        session,
        &source,
        import_key.as_deref(),
        &created_at,
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn insert_session(
    conn: &Connection,
    session: &NewSession,
    source: &str,
    import_key: Option<&str>,
) -> Result<String> {
    let id = new_id();
    write_session(conn, &id, session, source, import_key, &now())?;
    Ok(id)
}

fn write_session(
    conn: &Connection,
    id: &str,
    session: &NewSession,
    source: &str,
    import_key: Option<&str>,
    created_at: &str,
) -> Result<()> {
    if session.segments.is_empty() {
        return Err(Error::Invalid(
            "a session needs at least one segment".into(),
        ));
    }
    let started = session.segments.iter().map(|s| s.started_at).min().unwrap();
    let ended = session.segments.iter().map(|s| s.ended_at).max().unwrap();
    let now = now();
    conn.execute(
        "INSERT INTO sessions (id, instrument, started_at, ended_at, notes, source, import_key, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            session.instrument.as_str(),
            started.to_rfc3339(),
            ended.to_rfc3339(),
            session.notes,
            source,
            import_key,
            created_at,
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
    Ok(())
}
