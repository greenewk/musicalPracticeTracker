//! The practice timer. State lives in the database after every change, so a
//! crash, quit or restart never loses a running session.
//!
//! All functions take `now` so the logic is testable without a clock.

use crate::db::{Error, Result};
use crate::sessions::{add_session, NewSegment, NewSession};
use crate::settings;
use crate::Instrument;
use chrono::{DateTime, FixedOffset};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

type Dt = DateTime<FixedOffset>;

const ACTIVE_KEY: &str = "timer.active";
const DRAFT_KEY: &str = "timer.draft";

/// Segments shorter than this are dropped when a session stops (an
/// accidental switch, for example).
pub const MIN_SEGMENT_SECONDS: i64 = 5;

/// If the app was not seen running for longer than this (sleep, crash), the
/// user is asked whether to keep the gap.
pub const GAP_THRESHOLD_SECONDS: i64 = 15 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveSegment {
    pub tag_ids: Vec<String>,
    pub started_at: Dt,
    pub ended_at: Option<Dt>,
    /// Time counted before `running_since` (earlier runs, before pauses).
    pub accumulated_seconds: i64,
    /// Set while the segment is running; None while paused or ended.
    pub running_since: Option<Dt>,
    pub metronome_used: bool,
    pub bpm: Option<i64>,
    pub notes: Option<String>,
}

impl ActiveSegment {
    fn new(tag_ids: Vec<String>, now: Dt) -> Self {
        Self {
            tag_ids,
            started_at: now,
            ended_at: None,
            accumulated_seconds: 0,
            running_since: Some(now),
            metronome_used: false,
            bpm: None,
            notes: None,
        }
    }

    pub fn elapsed_seconds(&self, now: Dt) -> i64 {
        self.accumulated_seconds
            + self
                .running_since
                .map(|s| (now - s).num_seconds().max(0))
                .unwrap_or(0)
    }

    fn halt(&mut self, at: Dt) {
        self.accumulated_seconds = self.elapsed_seconds(at);
        self.running_since = None;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveSession {
    pub instrument: Instrument,
    pub started_at: Dt,
    pub segments: Vec<ActiveSegment>,
    pub notes: Option<String>,
    /// Last time the app confirmed it was alive while this session ran.
    pub last_heartbeat: Dt,
    /// Paused because the Mac sat idle (not by hand).
    #[serde(default)]
    pub auto_paused: bool,
    /// When the idle stretch began, so "I was still playing" can count it.
    #[serde(default)]
    pub idle_since: Option<Dt>,
}

impl ActiveSession {
    pub fn current(&self) -> &ActiveSegment {
        self.segments.last().expect("active session has a segment")
    }

    fn current_mut(&mut self) -> &mut ActiveSegment {
        self.segments
            .last_mut()
            .expect("active session has a segment")
    }

    pub fn is_paused(&self) -> bool {
        self.current().running_since.is_none()
    }

    pub fn elapsed_seconds(&self, now: Dt) -> i64 {
        self.segments.iter().map(|s| s.elapsed_seconds(now)).sum()
    }
}

/// A stopped session waiting for review. The UI may edit it before saving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub instrument: Instrument,
    pub notes: Option<String>,
    pub segments: Vec<DraftSegment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftSegment {
    pub tag_ids: Vec<String>,
    pub started_at: Dt,
    pub ended_at: Dt,
    pub duration_seconds: i64,
    pub metronome_used: bool,
    pub bpm: Option<i64>,
    pub notes: Option<String>,
}

/// A stretch of time when the app wasn't seen running.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gap {
    pub from: Dt,
    pub to: Dt,
}

fn save(conn: &Connection, s: &ActiveSession) -> Result<()> {
    settings::set(
        conn,
        ACTIVE_KEY,
        &serde_json::to_string(s).expect("serializable"),
    )
}

fn parse<T: for<'de> Deserialize<'de>>(raw: Option<String>, what: &str) -> Result<Option<T>> {
    raw.map(|v| {
        serde_json::from_str(&v).map_err(|e| Error::Invalid(format!("corrupt {what}: {e}")))
    })
    .transpose()
}

pub fn active(conn: &Connection) -> Result<Option<ActiveSession>> {
    parse(settings::get(conn, ACTIVE_KEY)?, "timer state")
}

fn require_active(conn: &Connection) -> Result<ActiveSession> {
    active(conn)?.ok_or_else(|| Error::Invalid("no session is running".into()))
}

pub fn draft(conn: &Connection) -> Result<Option<Draft>> {
    parse(settings::get(conn, DRAFT_KEY)?, "draft")
}

pub fn start(
    conn: &Connection,
    instrument: Instrument,
    tag_ids: Vec<String>,
    now: Dt,
) -> Result<ActiveSession> {
    if active(conn)?.is_some() {
        return Err(Error::Invalid("a session is already running".into()));
    }
    let s = ActiveSession {
        instrument,
        started_at: now,
        segments: vec![ActiveSegment::new(tag_ids, now)],
        notes: None,
        last_heartbeat: now,
        auto_paused: false,
        idle_since: None,
    };
    save(conn, &s)?;
    Ok(s)
}

/// End the current segment and start a new one at the same instant.
/// Switching while paused starts the new segment running.
pub fn switch(conn: &Connection, tag_ids: Vec<String>, now: Dt) -> Result<ActiveSession> {
    let mut s = require_active(conn)?;
    let cur = s.current_mut();
    cur.halt(now);
    cur.ended_at = Some(now);
    s.segments.push(ActiveSegment::new(tag_ids, now));
    s.last_heartbeat = now;
    s.auto_paused = false;
    s.idle_since = None;
    save(conn, &s)?;
    Ok(s)
}

/// Change the tags of the running segment without starting a new one.
pub fn retag_current(conn: &Connection, tag_ids: Vec<String>) -> Result<ActiveSession> {
    let mut s = require_active(conn)?;
    s.current_mut().tag_ids = tag_ids;
    save(conn, &s)?;
    Ok(s)
}

pub fn set_current_details(
    conn: &Connection,
    metronome_used: bool,
    bpm: Option<i64>,
    notes: Option<String>,
) -> Result<ActiveSession> {
    if let Some(b) = bpm {
        if !(20..=400).contains(&b) {
            return Err(Error::Invalid("BPM must be between 20 and 400".into()));
        }
    }
    let mut s = require_active(conn)?;
    let cur = s.current_mut();
    cur.metronome_used = metronome_used;
    cur.bpm = bpm;
    cur.notes = notes.filter(|n| !n.trim().is_empty());
    save(conn, &s)?;
    Ok(s)
}

pub fn pause(conn: &Connection, now: Dt) -> Result<ActiveSession> {
    let mut s = require_active(conn)?;
    s.current_mut().halt(now);
    s.last_heartbeat = now;
    s.auto_paused = false;
    s.idle_since = None;
    save(conn, &s)?;
    Ok(s)
}

pub fn resume(conn: &Connection, now: Dt) -> Result<ActiveSession> {
    let mut s = require_active(conn)?;
    if s.is_paused() {
        s.current_mut().running_since = Some(now);
    }
    s.last_heartbeat = now;
    s.auto_paused = false;
    s.idle_since = None;
    save(conn, &s)?;
    Ok(s)
}

/// No keyboard or mouse input since `idle_since`: pause, and don't count the
/// idle stretch (unless you say you were still playing). Returns None if
/// nothing was running.
pub fn auto_pause(conn: &Connection, idle_since: Dt, now: Dt) -> Result<Option<ActiveSession>> {
    let Some(mut s) = active(conn)? else {
        return Ok(None);
    };
    let Some(since) = s.current().running_since else {
        return Ok(None);
    };
    let from = idle_since.clamp(since, now);
    s.current_mut().halt(from);
    s.last_heartbeat = now;
    s.auto_paused = true;
    s.idle_since = Some(from);
    save(conn, &s)?;
    Ok(Some(s))
}

/// "I was still playing": undo an idle pause as if it never happened, so the
/// idle stretch and the time since both count. Leaves other pauses alone.
pub fn keep_idle_time(conn: &Connection, now: Dt) -> Result<Option<ActiveSession>> {
    let Some(mut s) = active(conn)? else {
        return Ok(None);
    };
    let (true, Some(from)) = (s.auto_paused && s.is_paused(), s.idle_since) else {
        return Ok(None);
    };
    s.current_mut().running_since = Some(from);
    s.last_heartbeat = now;
    s.auto_paused = false;
    s.idle_since = None;
    save(conn, &s)?;
    Ok(Some(s))
}

/// Record that the app is alive. Call every 30 seconds or so while running.
pub fn heartbeat(conn: &Connection, now: Dt) -> Result<()> {
    if let Some(mut s) = active(conn)? {
        s.last_heartbeat = now;
        save(conn, &s)?;
    }
    Ok(())
}

/// After launch or wake: was a running timer unattended for too long?
pub fn check_gap(conn: &Connection, now: Dt) -> Result<Option<Gap>> {
    let Some(s) = active(conn)? else {
        return Ok(None);
    };
    if s.is_paused() {
        return Ok(None);
    }
    let since = s
        .last_heartbeat
        .max(s.current().running_since.unwrap_or(s.last_heartbeat));
    Ok(
        ((now - since).num_seconds() > GAP_THRESHOLD_SECONDS).then_some(Gap {
            from: since,
            to: now,
        }),
    )
}

/// Don't count a gap: the running segment stops counting at the gap's start
/// and carries on from now.
pub fn drop_gap(conn: &Connection, gap: Gap) -> Result<ActiveSession> {
    let mut s = require_active(conn)?;
    let cur = s.current_mut();
    if cur.running_since.is_some() {
        cur.halt(gap.from);
        cur.running_since = Some(gap.to);
    }
    s.last_heartbeat = gap.to;
    save(conn, &s)?;
    Ok(s)
}

/// Stop the timer and turn the session into a draft for review.
pub fn stop(conn: &Connection, now: Dt) -> Result<Draft> {
    let s = require_active(conn)?;
    let mut segments: Vec<DraftSegment> = s
        .segments
        .iter()
        .map(|seg| DraftSegment {
            tag_ids: seg.tag_ids.clone(),
            started_at: seg.started_at,
            ended_at: seg.ended_at.unwrap_or(now),
            duration_seconds: seg.elapsed_seconds(now),
            metronome_used: seg.metronome_used,
            bpm: seg.bpm,
            notes: seg.notes.clone(),
        })
        .filter(|d| d.duration_seconds >= MIN_SEGMENT_SECONDS)
        .collect();
    // Never return an empty draft: keep the longest segment if all were short.
    if segments.is_empty() {
        let longest = s
            .segments
            .iter()
            .max_by_key(|x| x.elapsed_seconds(now))
            .unwrap();
        segments.push(DraftSegment {
            tag_ids: longest.tag_ids.clone(),
            started_at: longest.started_at,
            ended_at: longest.ended_at.unwrap_or(now),
            duration_seconds: longest.elapsed_seconds(now),
            metronome_used: longest.metronome_used,
            bpm: longest.bpm,
            notes: longest.notes.clone(),
        });
    }
    let draft = Draft {
        instrument: s.instrument,
        notes: s.notes.clone(),
        segments,
    };
    settings::set(
        conn,
        DRAFT_KEY,
        &serde_json::to_string(&draft).expect("serializable"),
    )?;
    settings::delete(conn, ACTIVE_KEY)?;
    Ok(draft)
}

/// Save a reviewed draft as a session. Returns the session id.
pub fn save_draft(conn: &mut Connection, draft: &Draft) -> Result<String> {
    if draft.segments.is_empty() {
        return Err(Error::Invalid(
            "a session needs at least one segment".into(),
        ));
    }
    let session = NewSession {
        instrument: draft.instrument,
        notes: draft.notes.clone().filter(|n| !n.trim().is_empty()),
        segments: draft
            .segments
            .iter()
            .map(|d| NewSegment {
                started_at: d.started_at,
                ended_at: d.ended_at,
                duration_seconds: d.duration_seconds,
                tag_ids: d.tag_ids.clone(),
                notes: d.notes.clone(),
                metronome_used: d.metronome_used,
                bpm: d.bpm,
            })
            .collect(),
    };
    let id = add_session(conn, &session)?;
    crate::clips::link_pending(conn, &id)?;
    settings::delete(conn, DRAFT_KEY)?;
    Ok(id)
}

pub fn discard_draft(conn: &Connection) -> Result<()> {
    crate::clips::release_pending(conn)?;
    settings::delete(conn, DRAFT_KEY)
}

/// Throw away a running session without saving it.
pub fn cancel(conn: &Connection) -> Result<()> {
    crate::clips::release_pending(conn)?;
    settings::delete(conn, ACTIVE_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;
    use crate::tags::{get_or_create_tag, TagKind};

    fn at(min: i64) -> Dt {
        DateTime::parse_from_rfc3339("2026-12-14T09:00:00-05:00").unwrap()
            + chrono::Duration::minutes(min)
    }

    #[test]
    fn idle_pause_trims_and_can_be_undone() {
        let conn = open_in_memory().unwrap();
        start(&conn, Instrument::Guitar, vec![], at(0)).unwrap();
        // Idle from minute 10, noticed at minute 25.
        let s = auto_pause(&conn, at(10), at(25)).unwrap().unwrap();
        assert!(s.is_paused() && s.auto_paused);
        assert_eq!(s.elapsed_seconds(at(40)), 10 * 60, "idle time not counted");
        assert!(auto_pause(&conn, at(25), at(26)).unwrap().is_none());
        // "I was still playing" at minute 30: everything since 0 counts.
        let s = keep_idle_time(&conn, at(30)).unwrap().unwrap();
        assert!(!s.is_paused() && !s.auto_paused && s.idle_since.is_none());
        assert_eq!(s.elapsed_seconds(at(30)), 30 * 60);
        // A plain resume after an idle pause drops the idle time.
        auto_pause(&conn, at(40), at(55)).unwrap();
        let s = resume(&conn, at(60)).unwrap();
        assert_eq!(s.elapsed_seconds(at(60)), 40 * 60);
        assert!(keep_idle_time(&conn, at(61)).unwrap().is_none());
        // Idle "since" before the segment ran is clamped to its start.
        switch(&conn, vec![], at(70)).unwrap();
        let s = auto_pause(&conn, at(50), at(85)).unwrap().unwrap();
        assert_eq!(s.current().elapsed_seconds(at(90)), 0);
        // A pause by hand can't be "kept".
        resume(&conn, at(90)).unwrap();
        pause(&conn, at(91)).unwrap();
        assert!(keep_idle_time(&conn, at(92)).unwrap().is_none());
        // Old saved state without the new fields still loads.
        let mut v: serde_json::Value =
            serde_json::from_str(&settings::get(&conn, ACTIVE_KEY).unwrap().unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("auto_paused");
        v.as_object_mut().unwrap().remove("idle_since");
        settings::set(&conn, ACTIVE_KEY, &v.to_string()).unwrap();
        assert!(!active(&conn).unwrap().unwrap().auto_paused);
    }

    #[test]
    fn medley_with_pause_and_switch() {
        let mut conn = open_in_memory().unwrap();
        let a = get_or_create_tag(&conn, "Slow Drag", Some(Instrument::Guitar), TagKind::Piece)
            .unwrap();
        let b = get_or_create_tag(&conn, "IBP", Some(Instrument::Guitar), TagKind::Piece).unwrap();
        start(&conn, Instrument::Guitar, vec![a.clone()], at(0)).unwrap();
        assert!(
            start(&conn, Instrument::Guitar, vec![], at(1)).is_err(),
            "only one running session"
        );
        pause(&conn, at(10)).unwrap();
        resume(&conn, at(15)).unwrap();
        let s = switch(&conn, vec![b.clone()], at(20)).unwrap();
        assert_eq!(
            s.segments[0].elapsed_seconds(at(99)),
            15 * 60,
            "paused 5 of 20 minutes"
        );
        assert_eq!(s.elapsed_seconds(at(30)), 25 * 60);
        let d = stop(&conn, at(30)).unwrap();
        assert!(active(&conn).unwrap().is_none());
        assert_eq!(
            draft(&conn).unwrap().as_ref(),
            Some(&d),
            "draft survives a restart"
        );
        assert_eq!(d.segments.len(), 2);
        assert_eq!(d.segments[0].ended_at, at(20));
        assert_eq!(
            d.segments[1].started_at,
            at(20),
            "no gap or overlap at a switch"
        );
        assert_eq!(d.segments[1].duration_seconds, 600);
        save_draft(&mut conn, &d).unwrap();
        assert!(draft(&conn).unwrap().is_none());
        let n: i64 = conn
            .query_row("SELECT SUM(duration_seconds) FROM segments", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 25 * 60);
    }

    #[test]
    fn accidental_switch_is_dropped() {
        let conn = open_in_memory().unwrap();
        start(&conn, Instrument::Piano, vec![], at(0)).unwrap();
        let now = at(10);
        switch(&conn, vec![], now).unwrap();
        switch(&conn, vec![], now + chrono::Duration::seconds(2)).unwrap();
        let d = stop(&conn, at(20)).unwrap();
        assert_eq!(d.segments.len(), 2);
    }

    #[test]
    fn sleep_gap_can_be_dropped() {
        let conn = open_in_memory().unwrap();
        start(&conn, Instrument::Guitar, vec![], at(0)).unwrap();
        heartbeat(&conn, at(10)).unwrap();
        assert!(check_gap(&conn, at(20)).unwrap().is_none());
        let gap = check_gap(&conn, at(70))
            .unwrap()
            .expect("60 minutes unseen");
        assert_eq!(gap.from, at(10));
        let s = drop_gap(&conn, gap).unwrap();
        assert_eq!(s.elapsed_seconds(at(75)), 15 * 60);
    }

    #[test]
    fn bpm_is_validated() {
        let conn = open_in_memory().unwrap();
        start(&conn, Instrument::Guitar, vec![], at(0)).unwrap();
        assert!(set_current_details(&conn, true, Some(900), None).is_err());
        let s = set_current_details(&conn, true, Some(96), Some("bar 9".into())).unwrap();
        assert_eq!(s.current().bpm, Some(96));
    }
}
