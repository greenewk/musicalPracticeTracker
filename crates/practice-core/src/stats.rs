//! Totals by tag and by attribute.
//!
//! Splitting rule (decided with Greene): a segment's time is split evenly
//! across the pieces it is tagged with. Technique and concept tags on the same
//! segment don't take a share; they get the segment's full time in the by-tag
//! view as an overlay. A segment with no piece tags splits evenly across all
//! its tags. Grouping by an attribute splits each piece's share evenly across
//! that piece's values (or the segment's override), so shares sum to 100%.

use crate::db::Result;
use crate::Instrument;
use chrono::{DateTime, FixedOffset};
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap};

pub const UNTAGGED: &str = "Untagged";
pub const NOT_SET: &str = "Not set";

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub instrument: Option<Instrument>,
    /// Inclusive start.
    pub from: Option<DateTime<FixedOffset>>,
    /// Exclusive end.
    pub to: Option<DateTime<FixedOffset>>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Total {
    pub label: String,
    pub seconds: f64,
    /// Share of the filtered total, 0..1.
    pub share: f64,
}

struct SegTag {
    id: String,
    name: String,
    is_piece: bool,
}

struct Seg {
    id: String,
    started_at: DateTime<FixedOffset>,
    seconds: f64,
    tags: Vec<SegTag>,
}

fn load_segments(conn: &Connection, f: &Filter) -> Result<Vec<Seg>> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.started_at, g.duration_seconds FROM segments g
         JOIN sessions s ON s.id = g.session_id
         WHERE (?1 IS NULL OR s.instrument = ?1)",
    )?;
    let inst = f.instrument.map(|i| i.as_str());
    let rows = stmt.query_map(params![inst], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut segs = Vec::new();
    for row in rows {
        let (id, started, secs) = row?;
        let t = DateTime::parse_from_rfc3339(&started)
            .map_err(|e| crate::Error::Invalid(format!("bad timestamp {started}: {e}")))?;
        if f.from.is_some_and(|from| t < from) || f.to.is_some_and(|to| t >= to) {
            continue;
        }
        segs.push(Seg {
            id,
            started_at: t,
            seconds: secs as f64,
            tags: vec![],
        });
    }
    let mut tag_stmt = conn.prepare(
        "SELECT st.segment_id, t.id, t.name, t.kind FROM segment_tags st JOIN tags t ON t.id = st.tag_id",
    )?;
    let mut by_seg: HashMap<String, Vec<SegTag>> = HashMap::new();
    for row in tag_stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })? {
        let (seg, id, name, kind) = row?;
        by_seg.entry(seg).or_default().push(SegTag {
            id,
            name,
            is_piece: kind == "piece",
        });
    }
    for s in &mut segs {
        if let Some(mut tags) = by_seg.remove(&s.id) {
            tags.sort_by(|a, b| a.name.cmp(&b.name));
            s.tags = tags;
        }
    }
    Ok(segs)
}

/// The tags that share a segment's time, and the share each gets.
fn primary_shares(seg: &Seg) -> Vec<(&SegTag, f64)> {
    let pieces: Vec<&SegTag> = seg.tags.iter().filter(|t| t.is_piece).collect();
    let primary: Vec<&SegTag> = if pieces.is_empty() {
        seg.tags.iter().collect()
    } else {
        pieces
    };
    let n = primary.len() as f64;
    primary.into_iter().map(|t| (t, seg.seconds / n)).collect()
}

fn finish(map: BTreeMap<String, f64>, total: f64) -> Vec<Total> {
    let mut out: Vec<Total> = map
        .into_iter()
        .map(|(label, seconds)| Total {
            share: if total > 0.0 { seconds / total } else { 0.0 },
            label,
            seconds,
        })
        .collect();
    out.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap()
            .then(a.label.cmp(&b.label))
    });
    out
}

/// Time per tag. Piece shares sum to the total; technique/concept tags that
/// ride along with a piece are counted as an overlay and are not in the shares' 100%.
pub fn by_tag(conn: &Connection, f: &Filter) -> Result<Vec<Total>> {
    let segs = load_segments(conn, f)?;
    let total: f64 = segs.iter().map(|s| s.seconds).sum();
    let mut map: BTreeMap<String, f64> = BTreeMap::new();
    for seg in &segs {
        if seg.tags.is_empty() {
            *map.entry(UNTAGGED.into()).or_default() += seg.seconds;
            continue;
        }
        for_each_tag_share(seg, |t, secs| {
            *map.entry(t.name.clone()).or_default() += secs;
        });
    }
    Ok(finish(map, total))
}

/// Calls `add` with the time each of a segment's tags gets: pieces split the
/// segment evenly, other tags that ride along get the full segment time.
fn for_each_tag_share(seg: &Seg, mut add: impl FnMut(&SegTag, f64)) {
    let shares = primary_shares(seg);
    for (t, share) in &shares {
        add(t, *share);
    }
    for t in seg
        .tags
        .iter()
        .filter(|t| !shares.iter().any(|(p, _)| p.id == t.id))
    {
        add(t, seg.seconds);
    }
}

/// Same split rule as `by_tag`, keyed by tag id. Untagged time is left out.
pub fn seconds_by_tag_id(conn: &Connection, f: &Filter) -> Result<HashMap<String, f64>> {
    let mut map: HashMap<String, f64> = HashMap::new();
    for seg in &load_segments(conn, f)? {
        for_each_tag_share(seg, |t, secs| {
            *map.entry(t.id.clone()).or_default() += secs;
        });
    }
    Ok(map)
}

/// Each filtered segment's seconds and the ids of all its tags.
pub fn segment_tag_ids(conn: &Connection, f: &Filter) -> Result<Vec<(f64, Vec<String>)>> {
    Ok(load_segments(conn, f)?
        .into_iter()
        .map(|s| (s.seconds, s.tags.into_iter().map(|t| t.id).collect()))
        .collect())
}

/// A segment's start, seconds and tag ids.
pub type TimedSegment = (DateTime<FixedOffset>, f64, Vec<String>);

/// Each filtered segment's start, seconds and the ids of all its tags.
pub fn segments_with_tag_ids(conn: &Connection, f: &Filter) -> Result<Vec<TimedSegment>> {
    Ok(load_segments(conn, f)?
        .into_iter()
        .map(|s| {
            (
                s.started_at,
                s.seconds,
                s.tags.into_iter().map(|t| t.id).collect(),
            )
        })
        .collect())
}

/// Time grouped by the values of one attribute, e.g. "Artist" or "Key".
pub fn by_attribute(conn: &Connection, attribute: &str, f: &Filter) -> Result<Vec<Total>> {
    let segs = load_segments(conn, f)?;
    let total: f64 = segs.iter().map(|s| s.seconds).sum();

    let mut tag_values: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT tav.tag_id, v.value FROM tag_attribute_values tav
         JOIN attribute_values v ON v.id = tav.attribute_value_id
         JOIN attributes a ON a.id = v.attribute_id
         WHERE a.name = ?1 COLLATE NOCASE",
    )?;
    for row in stmt.query_map(params![attribute], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (tag, value) = row?;
        tag_values.entry(tag).or_default().push(value);
    }
    let mut overrides: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT o.segment_id, v.value FROM segment_attribute_overrides o
         JOIN attribute_values v ON v.id = o.attribute_value_id
         JOIN attributes a ON a.id = v.attribute_id
         WHERE a.name = ?1 COLLATE NOCASE",
    )?;
    for row in stmt.query_map(params![attribute], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (seg, value) = row?;
        overrides.entry(seg).or_default().push(value);
    }

    let mut map: BTreeMap<String, f64> = BTreeMap::new();
    let mut add =
        |values: Option<&Vec<String>>, seconds: f64| match values.filter(|v| !v.is_empty()) {
            Some(vals) => {
                let each = seconds / vals.len() as f64;
                for v in vals {
                    *map.entry(v.clone()).or_default() += each;
                }
            }
            None => *map.entry(NOT_SET.into()).or_default() += seconds,
        };
    for seg in &segs {
        if let Some(ov) = overrides.get(&seg.id) {
            add(Some(ov), seg.seconds);
            continue;
        }
        if seg.tags.is_empty() {
            add(None, seg.seconds);
            continue;
        }
        for (t, share) in primary_shares(seg) {
            add(tag_values.get(&t.id), share);
        }
    }
    Ok(finish(map, total))
}

/// Headline numbers for a filter: total time, sessions and days practiced.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Summary {
    pub seconds: f64,
    pub sessions: usize,
    pub days: usize,
}

pub fn summary(conn: &Connection, f: &Filter) -> Result<Summary> {
    let mut stmt = conn.prepare(
        "SELECT g.session_id, g.started_at, g.duration_seconds FROM segments g
         JOIN sessions s ON s.id = g.session_id
         WHERE (?1 IS NULL OR s.instrument = ?1)",
    )?;
    let inst = f.instrument.map(|i| i.as_str());
    let rows = stmt.query_map(params![inst], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut sessions = std::collections::HashSet::new();
    let mut days = std::collections::HashSet::new();
    let mut seconds = 0.0;
    for row in rows {
        let (session, started, secs) = row?;
        let t = DateTime::parse_from_rfc3339(&started)
            .map_err(|e| crate::Error::Invalid(format!("bad timestamp {started}: {e}")))?;
        if f.from.is_some_and(|from| t < from) || f.to.is_some_and(|to| t >= to) {
            continue;
        }
        seconds += secs as f64;
        sessions.insert(session);
        days.insert(t.date_naive());
    }
    Ok(Summary {
        seconds,
        sessions: sessions.len(),
        days: days.len(),
    })
}
