//! Focuses: a named, ordered list of tags Greene is working on.

use crate::db::{new_id, now, Error, Result};
use crate::settings;
use crate::stats::{seconds_by_tag_id, segment_tag_ids, segments_with_tag_ids, Filter};
use crate::Instrument;
use chrono::{DateTime, FixedOffset};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize)]
pub struct Focus {
    pub id: String,
    pub name: String,
    pub instrument: Option<Instrument>,
    pub started_at: String,
    pub ended_at: Option<String>,
    /// Current items in order, excluding removed ones.
    pub item_ids: Vec<String>,
}

const COLUMNS: &str = "id, name, instrument, started_at, ended_at";

fn load(conn: &Connection, row: &Row) -> Result<Focus> {
    let id: String = row.get(0)?;
    let instrument: Option<String> = row.get(2)?;
    let mut stmt = conn.prepare(
        "SELECT tag_id FROM focus_items
         WHERE focus_id = ?1 AND removed_at IS NULL ORDER BY position",
    )?;
    let item_ids = stmt
        .query_map(params![id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(Focus {
        name: row.get(1)?,
        instrument: instrument.as_deref().and_then(Instrument::parse),
        started_at: row.get(3)?,
        ended_at: row.get(4)?,
        id,
        item_ids,
    })
}

fn query(conn: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Focus>> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query(args)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(load(conn, row)?);
    }
    Ok(out)
}

/// The active focus that applies to this instrument (its own, or one for both).
pub fn active_focus(conn: &Connection, instrument: Instrument) -> Result<Option<Focus>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM focuses
         WHERE ended_at IS NULL AND (instrument = ?1 OR instrument IS NULL)
         ORDER BY started_at DESC LIMIT 1"
    );
    Ok(query(conn, &sql, &[&instrument.as_str()])?
        .into_iter()
        .next())
}

fn clean_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("focus name is empty".into()));
    }
    Ok(name)
}

pub fn create_focus(
    conn: &Connection,
    name: &str,
    instrument: Option<Instrument>,
    tag_ids: &[String],
) -> Result<String> {
    let name = clean_name(name)?;
    let clash: bool = match instrument {
        Some(i) => active_focus(conn, i)?.is_some(),
        None => conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM focuses WHERE ended_at IS NULL)",
            [],
            |r| r.get(0),
        )?,
    };
    if clash {
        return Err(Error::Invalid(
            "this instrument already has an active focus; finish it first".into(),
        ));
    }
    let tx = conn.unchecked_transaction()?;
    let id = new_id();
    let now = now();
    tx.execute(
        "INSERT INTO focuses (id, name, instrument, started_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4, ?4)",
        params![id, name, instrument.map(|i| i.as_str()), now],
    )?;
    for (pos, tag_id) in tag_ids.iter().enumerate() {
        tx.execute(
            "INSERT OR IGNORE INTO focus_items (focus_id, tag_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, tag_id, pos as i64, now],
        )?;
    }
    tx.commit()?;
    Ok(id)
}

pub fn rename_focus(conn: &Connection, id: &str, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    conn.execute(
        "UPDATE focuses SET name = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, name, now()],
    )?;
    Ok(())
}

/// Replace the focus's items: order follows `tag_ids`; tags no longer listed
/// are marked removed (history kept); re-added tags come back with a fresh
/// `added_at` (one row per tag, so only the latest listing is remembered).
pub fn set_focus_items(conn: &mut Connection, id: &str, tag_ids: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    let now = now();
    let active: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT tag_id FROM focus_items WHERE focus_id = ?1 AND removed_at IS NULL")?;
        let rows = stmt.query_map(params![id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    tx.execute(
        "UPDATE focus_items SET removed_at = ?2 WHERE focus_id = ?1 AND removed_at IS NULL",
        params![id, now],
    )?;
    for (pos, tag_id) in tag_ids.iter().enumerate() {
        // Still listed: keep added_at. Removed earlier and back now: the row
        // restarts (added_at = now), so only the latest listing counts.
        let added_at = if active.contains(tag_id) {
            None
        } else {
            Some(&now)
        };
        let updated = tx.execute(
            "UPDATE focus_items
             SET position = ?3, removed_at = NULL, added_at = COALESCE(?4, added_at)
             WHERE focus_id = ?1 AND tag_id = ?2",
            params![id, tag_id, pos as i64, added_at],
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO focus_items (focus_id, tag_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, tag_id, pos as i64, now],
            )?;
        }
    }
    tx.execute(
        "UPDATE focuses SET updated_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn finish_focus(conn: &Connection, id: &str) -> Result<()> {
    let now = now();
    conn.execute(
        "UPDATE focuses SET ended_at = ?2, updated_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

/// Finished focuses, newest first.
pub fn past_focuses(conn: &Connection) -> Result<Vec<Focus>> {
    let sql =
        format!("SELECT {COLUMNS} FROM focuses WHERE ended_at IS NOT NULL ORDER BY ended_at DESC");
    query(conn, &sql, &[])
}

#[derive(Debug, Clone, Serialize)]
pub struct FocusItemView {
    pub tag_id: String,
    pub name: String,
    pub kind: String,
    pub last_played: Option<String>,
    pub seconds_in_focus: f64,
    pub last_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FocusView {
    pub focus: Focus,
    /// In Greene's order.
    pub items: Vec<FocusItemView>,
    pub week_focus_seconds: f64,
    pub week_other_seconds: f64,
}

fn parse_ts(s: &str) -> Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(s).map_err(|e| Error::Invalid(format!("bad timestamp {s}: {e}")))
}

/// Latest segment start and latest non-blank note (first line) for a tag on an instrument.
fn tag_facts(
    conn: &Connection,
    tag_id: &str,
    instrument: Instrument,
) -> Result<(Option<String>, Option<String>)> {
    let mut stmt = conn.prepare(
        "SELECT g.started_at, g.notes FROM segments g
         JOIN sessions s ON s.id = g.session_id
         JOIN segment_tags st ON st.segment_id = g.id
         WHERE st.tag_id = ?1 AND s.instrument = ?2
         ORDER BY julianday(g.started_at) DESC",
    )?;
    let mut rows = stmt.query(params![tag_id, instrument.as_str()])?;
    let (mut last_played, mut last_note) = (None, None);
    while let Some(row) = rows.next()? {
        if last_played.is_none() {
            last_played = Some(row.get::<_, String>(0)?);
        }
        if last_note.is_none() {
            let notes: Option<String> = row.get(1)?;
            last_note = notes
                .as_deref()
                .map(str::trim)
                .and_then(|n| n.lines().next())
                .filter(|l| !l.is_empty())
                .map(str::to_string);
        }
        if last_played.is_some() && last_note.is_some() {
            break;
        }
    }
    Ok((last_played, last_note))
}

/// The active focus for this instrument with plain facts per item, in order,
/// and the week split (segments touching a current item vs. everything else).
pub fn focus_view(
    conn: &Connection,
    instrument: Instrument,
    week_start: DateTime<FixedOffset>,
) -> Result<Option<FocusView>> {
    let Some(focus) = active_focus(conn, instrument)? else {
        return Ok(None);
    };
    let secs = seconds_by_tag_id(
        conn,
        &Filter {
            instrument: Some(instrument),
            from: Some(parse_ts(&focus.started_at)?),
            to: focus.ended_at.as_deref().map(parse_ts).transpose()?,
        },
    )?;
    let mut items = Vec::new();
    for tag_id in &focus.item_ids {
        let (name, kind, archived): (String, String, bool) = conn.query_row(
            "SELECT name, kind, archived FROM tags WHERE id = ?1",
            params![tag_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if archived {
            continue;
        }
        let (last_played, last_note) = tag_facts(conn, tag_id, instrument)?;
        items.push(FocusItemView {
            tag_id: tag_id.clone(),
            name,
            kind,
            last_played,
            seconds_in_focus: secs.get(tag_id).copied().unwrap_or(0.0),
            last_note,
        });
    }
    let (mut week_focus_seconds, mut week_other_seconds) = (0.0, 0.0);
    for (seconds, tags) in segment_tag_ids(
        conn,
        &Filter {
            instrument: Some(instrument),
            from: Some(week_start),
            to: None,
        },
    )? {
        if tags.iter().any(|t| focus.item_ids.contains(t)) {
            week_focus_seconds += seconds;
        } else {
            week_other_seconds += seconds;
        }
    }
    Ok(Some(FocusView {
        focus,
        items,
        week_focus_seconds,
        week_other_seconds,
    }))
}

/// When an item was listed: `(added_at, removed_at)`.
type Window = (DateTime<FixedOffset>, Option<DateTime<FixedOffset>>);

/// Seconds on the focus, between its start and end (or now), on its
/// instrument (both if none). A segment counts once, in full, if any of its
/// tags was listed when the segment started: `added_at <= started_at` and
/// (not removed, or `started_at < removed_at`).
pub fn focus_totals(conn: &Connection, focus_id: &str) -> Result<f64> {
    let (instrument, started, ended): (Option<String>, String, Option<String>) = conn.query_row(
        "SELECT instrument, started_at, ended_at FROM focuses WHERE id = ?1",
        params![focus_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let mut stmt =
        conn.prepare("SELECT tag_id, added_at, removed_at FROM focus_items WHERE focus_id = ?1")?;
    let mut windows: HashMap<String, Window> = HashMap::new();
    let mut rows = stmt.query(params![focus_id])?;
    while let Some(row) = rows.next()? {
        let removed: Option<String> = row.get(2)?;
        windows.insert(
            row.get(0)?,
            (
                parse_ts(&row.get::<_, String>(1)?)?,
                removed.as_deref().map(parse_ts).transpose()?,
            ),
        );
    }
    let segments = segments_with_tag_ids(
        conn,
        &Filter {
            instrument: instrument.as_deref().and_then(Instrument::parse),
            from: Some(parse_ts(&started)?),
            to: ended.as_deref().map(parse_ts).transpose()?,
        },
    )?;
    Ok(segments
        .into_iter()
        .filter(|(at, _, tags)| {
            tags.iter().any(|t| {
                windows.get(t).is_some_and(|(added, removed)| {
                    *at >= *added && removed.is_none_or(|r| *at < r)
                })
            })
        })
        .map(|(_, seconds, _)| seconds)
        .sum())
}

const RUSTY_MIN_SESSIONS: usize = 10;
const QUIET_DAYS: i64 = 30;
const RUSTY_SHOWN: usize = 3;

/// A tag Greene played a lot on this instrument but not lately.
#[derive(Debug, Clone, Serialize)]
pub struct RustyTag {
    pub tag_id: String,
    pub name: String,
    pub sessions: usize,
    /// Start of the last session containing the tag.
    pub last_played: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Nudges {
    pub rusty: Vec<RustyTag>,
    /// Tags Greene took off the rusty list (snoozed or for good), still in effect.
    pub hidden: Vec<HiddenRusty>,
    /// Other instruments with no session in 30+ days: `(instrument, last session start)`.
    pub idle_instruments: Vec<(Instrument, Option<String>)>,
}

/// Rusty tags for `instrument` (10+ sessions, none in the last 30 days, not in
/// the active focus, top 3 by sessions then name) and other instruments that
/// have been quiet for 30+ days after being played at least once.
pub fn nudges(
    conn: &Connection,
    instrument: Instrument,
    now: DateTime<FixedOffset>,
) -> Result<Nudges> {
    let cutoff = now - chrono::Duration::days(QUIET_DAYS);
    let in_focus = active_focus(conn, instrument)?
        .map(|f| f.item_ids)
        .unwrap_or_default();
    let hidden = hidden_rusty(conn, now)?;
    let hidden_ids: std::collections::HashSet<&str> =
        hidden.iter().map(|h| h.tag_id.as_str()).collect();

    let mut stmt = conn.prepare(
        "SELECT DISTINCT t.id, t.name, s.id, s.started_at
         FROM tags t
         JOIN segment_tags st ON st.tag_id = t.id
         JOIN segments g ON g.id = st.segment_id
         JOIN sessions s ON s.id = g.session_id
         WHERE s.instrument = ?1 AND t.archived = 0 AND t.practice_only = 0",
    )?;
    let mut rows = stmt.query(params![instrument.as_str()])?;
    // tag id -> (name, session count, latest session start)
    let mut per_tag: HashMap<String, (String, usize, DateTime<FixedOffset>)> = HashMap::new();
    while let Some(row) = rows.next()? {
        let tag_id: String = row.get(0)?;
        let started = parse_ts(&row.get::<_, String>(3)?)?;
        let entry = per_tag.entry(tag_id).or_insert((row.get(1)?, 0, started));
        entry.1 += 1;
        if started > entry.2 {
            entry.2 = started;
        }
    }
    let mut rusty: Vec<RustyTag> = per_tag
        .into_iter()
        .filter(|(id, (_, n, last))| {
            *n >= RUSTY_MIN_SESSIONS
                && *last < cutoff
                && !in_focus.contains(id)
                && !hidden_ids.contains(id.as_str())
        })
        .map(|(tag_id, (name, sessions, last))| RustyTag {
            tag_id,
            name,
            sessions,
            last_played: last.to_rfc3339(),
        })
        .collect();
    rusty.sort_by(|a, b| b.sessions.cmp(&a.sessions).then(a.name.cmp(&b.name)));
    rusty.truncate(RUSTY_SHOWN);

    let mut idle_instruments = Vec::new();
    for other in [Instrument::Guitar, Instrument::Piano] {
        if other == instrument {
            continue;
        }
        let mut stmt = conn.prepare("SELECT started_at FROM sessions WHERE instrument = ?1")?;
        let starts = stmt
            .query_map(params![other.as_str()], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut latest: Option<(DateTime<FixedOffset>, String)> = None;
        for s in starts {
            let t = parse_ts(&s)?;
            if latest.as_ref().is_none_or(|(l, _)| t > *l) {
                latest = Some((t, s));
            }
        }
        if let Some((t, s)) = latest {
            if t < now - chrono::Duration::days(QUIET_DAYS) {
                idle_instruments.push((other, Some(s)));
            }
        }
    }
    Ok(Nudges {
        rusty,
        hidden,
        idle_instruments,
    })
}

/// app_state key holding `{tag_id: until}`; `until` is null for "never suggest".
const RUSTY_HIDDEN_KEY: &str = "rusty_hidden";

/// A tag taken off the "getting rusty" list.
#[derive(Debug, Clone, Serialize)]
pub struct HiddenRusty {
    pub tag_id: String,
    pub name: String,
    /// When the snooze ends; `None` means hidden until Greene shows it again.
    pub until: Option<String>,
}

fn hidden_map(conn: &Connection) -> Result<BTreeMap<String, Option<String>>> {
    Ok(settings::get(conn, RUSTY_HIDDEN_KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

fn save_hidden_map(conn: &Connection, map: &BTreeMap<String, Option<String>>) -> Result<()> {
    let json = serde_json::to_string(map).map_err(|e| Error::Invalid(e.to_string()))?;
    settings::set(conn, RUSTY_HIDDEN_KEY, &json)
}

/// Take a tag off the rusty list until `until`, or for good when `None`.
pub fn hide_rusty(
    conn: &Connection,
    tag_id: &str,
    until: Option<DateTime<FixedOffset>>,
) -> Result<()> {
    let mut map = hidden_map(conn)?;
    map.insert(tag_id.to_string(), until.map(|u| u.to_rfc3339()));
    save_hidden_map(conn, &map)
}

/// Let a hidden tag show on the rusty list again.
pub fn unhide_rusty(conn: &Connection, tag_id: &str) -> Result<()> {
    let mut map = hidden_map(conn)?;
    if map.remove(tag_id).is_some() {
        save_hidden_map(conn, &map)?;
    }
    Ok(())
}

/// Hidden tags still in effect at `now` (expired snoozes and deleted tags are
/// left out), sorted by name.
pub fn hidden_rusty(conn: &Connection, now: DateTime<FixedOffset>) -> Result<Vec<HiddenRusty>> {
    let mut out = Vec::new();
    for (tag_id, until) in hidden_map(conn)? {
        if let Some(u) = &until {
            match DateTime::parse_from_rfc3339(u) {
                Ok(t) if t > now => {}
                _ => continue,
            }
        }
        let name: Option<String> = conn
            .query_row(
                "SELECT name FROM tags WHERE id = ?1",
                params![tag_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(name) = name {
            out.push(HiddenRusty {
                tag_id,
                name,
                until,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}
