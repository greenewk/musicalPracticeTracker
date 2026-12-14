//! Saved recordings: "save the last few minutes" while practising.
//!
//! The app keeps a rolling buffer in memory during a session and writes a
//! file only when you ask. This module records where that file is and links
//! it to the session and the tags that were playing.

use crate::db::{new_id, now, Result};
use crate::journal::TagRef;
use crate::Instrument;
use chrono::{DateTime, FixedOffset};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

type Dt = DateTime<FixedOffset>;

pub struct NewClip<'a> {
    pub instrument: Instrument,
    pub started_at: Dt,
    pub ended_at: Dt,
    pub path: &'a str,
    pub tag_ids: &'a [String],
    /// Recorded during the running session, which isn't saved yet.
    pub pending: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClipView {
    pub id: String,
    pub instrument: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: i64,
    pub path: String,
    pub session_id: Option<String>,
    pub tags: Vec<TagRef>,
}

pub fn add_clip(conn: &Connection, c: &NewClip) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO clips (id, instrument, started_at, ended_at, path, pending, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            c.instrument.as_str(),
            c.started_at.to_rfc3339(),
            c.ended_at.to_rfc3339(),
            c.path,
            c.pending,
            now()
        ],
    )?;
    for t in c.tag_ids {
        conn.execute(
            "INSERT OR IGNORE INTO clip_tags (clip_id, tag_id) VALUES (?1, ?2)",
            params![id, t],
        )?;
    }
    Ok(id)
}

/// The running session was saved: attach its clips to it.
pub fn link_pending(conn: &Connection, session_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE clips SET session_id = ?1, pending = 0 WHERE pending = 1",
        params![session_id],
    )?;
    Ok(())
}

/// The running session was thrown away: keep its clips, unattached.
pub fn release_pending(conn: &Connection) -> Result<()> {
    conn.execute("UPDATE clips SET pending = 0 WHERE pending = 1", [])?;
    Ok(())
}

/// Forget a clip (the app deletes the file).
pub fn delete_clip(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM clips WHERE id = ?1", params![id])?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct ClipQuery {
    pub session_ids: Vec<String>,
    pub tag_id: Option<String>,
    pub id: Option<String>,
}

/// Clips newest first. With no filter, every clip.
pub fn list(conn: &Connection, q: &ClipQuery) -> Result<Vec<ClipView>> {
    let mut sql = String::from(
        "SELECT c.id, c.instrument, c.started_at, c.ended_at, c.path, c.session_id FROM clips c WHERE 1=1",
    );
    let mut args: Vec<String> = Vec::new();
    if !q.session_ids.is_empty() {
        sql += &format!(
            " AND c.session_id IN ({})",
            vec!["?"; q.session_ids.len()].join(",")
        );
        args.extend(q.session_ids.iter().cloned());
    }
    if let Some(t) = &q.tag_id {
        sql += " AND EXISTS (SELECT 1 FROM clip_tags ct WHERE ct.clip_id = c.id AND ct.tag_id = ?)";
        args.push(t.clone());
    }
    if let Some(id) = &q.id {
        sql += " AND c.id = ?";
        args.push(id.clone());
    }
    sql += " ORDER BY c.started_at DESC";
    let mut stmt = conn.prepare(&sql)?;
    let mut out: Vec<ClipView> = stmt
        .query_map(rusqlite::params_from_iter(args.iter()), |r| {
            Ok(ClipView {
                id: r.get(0)?,
                instrument: r.get(1)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                duration_seconds: 0,
                path: r.get(4)?,
                session_id: r.get(5)?,
                tags: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    if out.is_empty() {
        return Ok(out);
    }
    let ids: Vec<&str> = out.iter().map(|c| c.id.as_str()).collect();
    let mut t_stmt = conn.prepare(&format!(
        "SELECT ct.clip_id, t.id, t.name, t.kind FROM clip_tags ct JOIN tags t ON t.id = ct.tag_id
         WHERE ct.clip_id IN ({}) ORDER BY CASE t.kind WHEN 'piece' THEN 0 ELSE 1 END, t.name",
        vec!["?"; ids.len()].join(",")
    ))?;
    let mut tags: HashMap<String, Vec<TagRef>> = HashMap::new();
    for row in t_stmt.query_map(rusqlite::params_from_iter(ids.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            TagRef {
                id: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
            },
        ))
    })? {
        let (c, t) = row?;
        tags.entry(c).or_default().push(t);
    }
    for c in &mut out {
        c.tags = tags.remove(&c.id).unwrap_or_default();
        if let (Ok(a), Ok(b)) = (
            DateTime::parse_from_rfc3339(&c.started_at),
            DateTime::parse_from_rfc3339(&c.ended_at),
        ) {
            c.duration_seconds = (b - a).num_seconds().max(0);
        }
    }
    Ok(out)
}

/// A readable, filesystem-safe file name (without extension), like
/// "2026-12-14 19.48 Guitar - Slow Drag + Alternating bass".
pub fn file_stem(started_at: Dt, instrument: Instrument, tag_names: &[String]) -> String {
    let inst = match instrument {
        Instrument::Guitar => "Guitar",
        Instrument::Piano => "Piano",
    };
    let mut stem = format!("{} {inst}", started_at.format("%Y-%m-%d %H.%M"));
    if !tag_names.is_empty() {
        let names: String = tag_names
            .join(" + ")
            .chars()
            .map(|c| {
                if "/\\:*?\"<>|".contains(c) || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let names: String = names.chars().take(80).collect();
        stem = format!("{stem} - {}", names.trim());
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;
    use crate::tags::{get_or_create_tag, merge_tags, TagKind};
    use crate::timer;

    fn at(min: i64) -> Dt {
        DateTime::parse_from_rfc3339("2026-12-14T19:00:00-05:00").unwrap()
            + chrono::Duration::minutes(min)
    }

    #[test]
    fn clip_links_to_the_session_when_it_is_saved() {
        let mut conn = open_in_memory().unwrap();
        let a = get_or_create_tag(&conn, "Slow Drag", Some(Instrument::Guitar), TagKind::Piece)
            .unwrap();
        timer::start(&conn, Instrument::Guitar, vec![a.clone()], at(0)).unwrap();
        add_clip(
            &conn,
            &NewClip {
                instrument: Instrument::Guitar,
                started_at: at(5),
                ended_at: at(10),
                path: "/tmp/x.m4a",
                tag_ids: std::slice::from_ref(&a),
                pending: true,
            },
        )
        .unwrap();
        let d = timer::stop(&conn, at(20)).unwrap();
        let sid = timer::save_draft(&mut conn, &d).unwrap();
        let by_session = list(
            &conn,
            &ClipQuery {
                session_ids: vec![sid.clone()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_session.len(), 1);
        assert_eq!(by_session[0].duration_seconds, 300);
        assert_eq!(by_session[0].tags[0].name, "Slow Drag");
        let by_tag = list(
            &conn,
            &ClipQuery {
                tag_id: Some(a.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_tag.len(), 1);
        // The journal shows it too.
        let j = crate::journal::sessions(&conn, &Default::default()).unwrap();
        assert_eq!(j[0].clips.len(), 1);
    }

    #[test]
    fn discarded_session_keeps_clip_unattached_and_merge_moves_tags() {
        let mut conn = open_in_memory().unwrap();
        let a = get_or_create_tag(&conn, "IBP", Some(Instrument::Guitar), TagKind::Piece).unwrap();
        let b = get_or_create_tag(&conn, "Ibp", Some(Instrument::Guitar), TagKind::Piece).unwrap();
        timer::start(&conn, Instrument::Guitar, vec![b.clone()], at(0)).unwrap();
        add_clip(
            &conn,
            &NewClip {
                instrument: Instrument::Guitar,
                started_at: at(1),
                ended_at: at(2),
                path: "/tmp/y.m4a",
                tag_ids: std::slice::from_ref(&b),
                pending: true,
            },
        )
        .unwrap();
        timer::cancel(&conn).unwrap();
        let all = list(&conn, &Default::default()).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].session_id.is_none());
        // A later session must not adopt it.
        timer::start(&conn, Instrument::Guitar, vec![], at(30)).unwrap();
        let d = timer::stop(&conn, at(40)).unwrap();
        timer::save_draft(&mut conn, &d).unwrap();
        assert!(list(&conn, &Default::default()).unwrap()[0]
            .session_id
            .is_none());
        // The tag a clip uses isn't deleted outright.
        assert!(!crate::tags::delete_or_archive(&conn, &b).unwrap());
        merge_tags(&mut conn, &a, &b).unwrap();
        assert_eq!(list(&conn, &Default::default()).unwrap()[0].tags[0].id, a);
    }

    #[test]
    fn file_names_are_safe() {
        let s = file_stem(
            at(48),
            Instrument::Guitar,
            &["AC/DC: Riff?".into(), "Slide".into()],
        );
        assert_eq!(s, "2026-12-14 19.48 Guitar - AC-DC- Riff- + Slide");
        assert_eq!(
            file_stem(at(0), Instrument::Piano, &[]),
            "2026-12-14 19.00 Piano"
        );
    }
}
