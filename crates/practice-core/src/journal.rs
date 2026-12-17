//! Read models for the UI: the journal, tag lists and attributes.

use crate::db::Result;
use crate::Instrument;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct TagRef {
    pub id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SegmentView {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: i64,
    pub notes: Option<String>,
    pub metronome_used: bool,
    pub bpm: Option<i64>,
    pub tags: Vec<TagRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub id: String,
    pub instrument: String,
    pub started_at: String,
    pub ended_at: String,
    pub notes: Option<String>,
    pub source: String,
    pub duration_seconds: i64,
    pub segments: Vec<SegmentView>,
    /// Recordings saved during this session.
    pub clips: Vec<crate::clips::ClipView>,
}

#[derive(Debug, Clone, Default)]
pub struct JournalQuery {
    pub instrument: Option<Instrument>,
    /// Matches tag names and session/segment notes.
    pub search: Option<String>,
    pub tag_id: Option<String>,
    pub limit: i64,
    pub offset: i64,
}

/// Sessions newest first, with their segments and tags.
pub fn sessions(conn: &Connection, q: &JournalQuery) -> Result<Vec<SessionView>> {
    let like = q
        .search
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("%{}%", s.trim()));
    let mut stmt = conn.prepare(
        "SELECT s.id, s.instrument, s.started_at, s.ended_at, s.notes, s.source FROM sessions s
         WHERE (?1 IS NULL OR s.instrument = ?1)
           AND (?2 IS NULL OR s.notes LIKE ?2 OR EXISTS (
                 SELECT 1 FROM segments g LEFT JOIN segment_tags st ON st.segment_id = g.id
                 LEFT JOIN tags t ON t.id = st.tag_id
                 WHERE g.session_id = s.id AND (t.name LIKE ?2 OR g.notes LIKE ?2)))
           AND (?3 IS NULL OR EXISTS (
                 SELECT 1 FROM segments g JOIN segment_tags st ON st.segment_id = g.id
                 WHERE g.session_id = s.id AND st.tag_id = ?3))
         ORDER BY s.started_at DESC LIMIT ?4 OFFSET ?5",
    )?;
    let limit = if q.limit <= 0 { 50 } else { q.limit };
    let mut out: Vec<SessionView> = stmt
        .query_map(
            params![
                q.instrument.map(|i| i.as_str()),
                like,
                q.tag_id,
                limit,
                q.offset
            ],
            |r| {
                Ok(SessionView {
                    id: r.get(0)?,
                    instrument: r.get(1)?,
                    started_at: r.get(2)?,
                    ended_at: r.get(3)?,
                    notes: r.get(4)?,
                    source: r.get(5)?,
                    duration_seconds: 0,
                    segments: vec![],
                    clips: vec![],
                })
            },
        )?
        .collect::<std::result::Result<_, _>>()?;
    if out.is_empty() {
        return Ok(out);
    }
    let ids: Vec<&str> = out.iter().map(|s| s.id.as_str()).collect();
    let placeholders = vec!["?"; ids.len()].join(",");
    let mut seg_stmt = conn.prepare(&format!(
        "SELECT id, session_id, started_at, ended_at, duration_seconds, notes, metronome_used, bpm
         FROM segments WHERE session_id IN ({placeholders}) ORDER BY started_at"
    ))?;
    let mut by_session: HashMap<String, Vec<SegmentView>> = HashMap::new();
    let mut seg_ids = Vec::new();
    for row in seg_stmt.query_map(rusqlite::params_from_iter(ids.iter()), |r| {
        Ok((
            r.get::<_, String>(1)?,
            SegmentView {
                id: r.get(0)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                duration_seconds: r.get(4)?,
                notes: r.get(5)?,
                metronome_used: r.get(6)?,
                bpm: r.get(7)?,
                tags: vec![],
            },
        ))
    })? {
        let (sid, seg) = row?;
        seg_ids.push(seg.id.clone());
        by_session.entry(sid).or_default().push(seg);
    }
    let mut tags_by_seg: HashMap<String, Vec<TagRef>> = HashMap::new();
    if !seg_ids.is_empty() {
        let ph = vec!["?"; seg_ids.len()].join(",");
        let mut t_stmt = conn.prepare(&format!(
            "SELECT st.segment_id, t.id, t.name, t.kind FROM segment_tags st JOIN tags t ON t.id = st.tag_id
             WHERE st.segment_id IN ({ph}) ORDER BY CASE t.kind WHEN 'piece' THEN 0 ELSE 1 END, t.name"
        ))?;
        for row in t_stmt.query_map(rusqlite::params_from_iter(seg_ids.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                TagRef {
                    id: r.get(1)?,
                    name: r.get(2)?,
                    kind: r.get(3)?,
                },
            ))
        })? {
            let (seg, t) = row?;
            tags_by_seg.entry(seg).or_default().push(t);
        }
    }
    let mut clips_by_session: HashMap<String, Vec<crate::clips::ClipView>> = HashMap::new();
    for c in crate::clips::list(
        conn,
        &crate::clips::ClipQuery {
            session_ids: out.iter().map(|s| s.id.clone()).collect(),
            ..Default::default()
        },
    )? {
        if let Some(sid) = c.session_id.clone() {
            clips_by_session.entry(sid).or_default().push(c);
        }
    }
    for s in &mut out {
        let mut clips = clips_by_session.remove(&s.id).unwrap_or_default();
        clips.reverse(); // oldest first within a session
        s.clips = clips;
        let mut segs = by_session.remove(&s.id).unwrap_or_default();
        for g in &mut segs {
            g.tags = tags_by_seg.remove(&g.id).unwrap_or_default();
        }
        s.duration_seconds = segs.iter().map(|g| g.duration_seconds).sum();
        s.segments = segs;
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct AttributeValueRef {
    pub attribute: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagSummary {
    pub id: String,
    pub name: String,
    pub instrument: Option<String>,
    pub kind: String,
    pub practice_only: bool,
    pub archived: bool,
    pub sessions: i64,
    /// Total time in segments carrying this tag (not split; see stats for splits).
    pub seconds: i64,
    pub last_practiced: Option<String>,
    pub values: Vec<AttributeValueRef>,
}

/// All tags with usage, most recently practiced first. Used by the quick
/// switcher (recent first) and the tag manager.
pub fn tags(
    conn: &Connection,
    instrument: Option<Instrument>,
    include_archived: bool,
) -> Result<Vec<TagSummary>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.instrument, t.kind, t.practice_only, t.archived,
                COUNT(DISTINCT g.session_id), IFNULL(SUM(g.duration_seconds), 0), MAX(g.started_at)
         FROM tags t
         LEFT JOIN segment_tags st ON st.tag_id = t.id
         LEFT JOIN segments g ON g.id = st.segment_id
         WHERE (?1 IS NULL OR t.instrument IS NULL OR t.instrument = ?1)
           AND (?2 OR t.archived = 0)
         GROUP BY t.id
         ORDER BY MAX(g.started_at) IS NULL, MAX(g.started_at) DESC, t.name",
    )?;
    let mut out: Vec<TagSummary> = stmt
        .query_map(
            params![instrument.map(|i| i.as_str()), include_archived],
            |r| {
                Ok(TagSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    instrument: r.get(2)?,
                    kind: r.get(3)?,
                    practice_only: r.get(4)?,
                    archived: r.get(5)?,
                    sessions: r.get(6)?,
                    seconds: r.get(7)?,
                    last_practiced: r.get(8)?,
                    values: vec![],
                })
            },
        )?
        .collect::<std::result::Result<_, _>>()?;
    let mut vstmt = conn.prepare(
        "SELECT tav.tag_id, a.name, v.value FROM tag_attribute_values tav
         JOIN attribute_values v ON v.id = tav.attribute_value_id
         JOIN attributes a ON a.id = v.attribute_id ORDER BY a.name, v.value",
    )?;
    let mut vals: HashMap<String, Vec<AttributeValueRef>> = HashMap::new();
    for row in vstmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            AttributeValueRef {
                attribute: r.get(1)?,
                value: r.get(2)?,
            },
        ))
    })? {
        let (tag, v) = row?;
        vals.entry(tag).or_default().push(v);
    }
    for t in &mut out {
        t.values = vals.remove(&t.id).unwrap_or_default();
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct AttributeView {
    pub id: String,
    pub name: String,
    pub values: Vec<String>,
}

pub fn attributes(conn: &Connection) -> Result<Vec<AttributeView>> {
    let mut stmt = conn.prepare("SELECT id, name FROM attributes ORDER BY rowid")?;
    let mut out: Vec<AttributeView> = stmt
        .query_map([], |r| {
            Ok(AttributeView {
                id: r.get(0)?,
                name: r.get(1)?,
                values: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut vstmt = conn.prepare(
        "SELECT attribute_id, value FROM attribute_values ORDER BY value COLLATE NOCASE",
    )?;
    let mut vals: HashMap<String, Vec<String>> = HashMap::new();
    for row in vstmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (a, v) = row?;
        vals.entry(a).or_default().push(v);
    }
    for a in &mut out {
        a.values = vals.remove(&a.id).unwrap_or_default();
    }
    Ok(out)
}
