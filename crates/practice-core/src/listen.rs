//! Auto-pause: decide from microphone loudness whether you're playing.
//!
//! Only loudness numbers come in here, one reading about every 100 ms.
//! (The separate replay buffer, if switched on, keeps the last few minutes
//! of audio in memory only, until you save a clip or the session ends.)
//!
//! The detector learns the room's background level (the "floor") and treats
//! anything clearly above it as sound. It answers two questions:
//! how long has it been quiet, and are you playing steadily right now.

use crate::db::Result;
use crate::settings;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const SETTINGS_KEY: &str = "listen";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sensitivity {
    Low,
    Normal,
    High,
}

impl Sensitivity {
    /// How far above the background a sound must be to count, in dB.
    fn margin_db(self) -> f32 {
        match self {
            Sensitivity::Low => 18.0,
            Sensitivity::Normal => 12.0,
            Sensitivity::High => 8.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenSettings {
    pub enabled: bool,
    /// Quiet this long pauses the session.
    pub pause_after_seconds: i64,
    pub sensitivity: Sensitivity,
    /// Resume a session the mic paused when steady playing comes back.
    pub auto_resume: bool,
    /// Keep the last few minutes in memory so they can be saved as a clip.
    pub replay_enabled: bool,
    pub replay_minutes: i64,
}

impl Default for ListenSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            pause_after_seconds: 120,
            sensitivity: Sensitivity::Normal,
            auto_resume: true,
            replay_enabled: true,
            replay_minutes: 5,
        }
    }
}

pub const MIN_PAUSE_AFTER_SECONDS: i64 = 60;
pub const MAX_PAUSE_AFTER_SECONDS: i64 = 10 * 60;
pub const MAX_REPLAY_MINUTES: i64 = 15;

/// Default shortcut for saving the last few minutes.
pub const DEFAULT_CLIP_HOTKEY: &str = "Control+Alt+KeyR";
pub const CLIP_HOTKEY_KEY: &str = "clip_hotkey";

pub fn get_settings(conn: &Connection) -> Result<ListenSettings> {
    Ok(settings::get(conn, SETTINGS_KEY)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub fn set_settings(conn: &Connection, s: &ListenSettings) -> Result<ListenSettings> {
    let mut s = s.clone();
    s.pause_after_seconds = s
        .pause_after_seconds
        .clamp(MIN_PAUSE_AFTER_SECONDS, MAX_PAUSE_AFTER_SECONDS);
    s.replay_minutes = s.replay_minutes.clamp(1, MAX_REPLAY_MINUTES);
    settings::set(conn, SETTINGS_KEY, &serde_json::to_string(&s).unwrap())?;
    Ok(s)
}

/// Turn a slice of samples (-1.0..1.0) into a level in dBFS.
pub fn level_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return SILENCE_DB;
    }
    let mean_sq = samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32;
    (10.0 * mean_sq.max(1e-12).log10()).max(SILENCE_DB)
}

const SILENCE_DB: f32 = -100.0;
/// The floor never goes below or above these, so a dead-quiet room or a
/// loud first reading can't make the threshold silly.
const FLOOR_MIN_DB: f32 = -80.0;
const FLOOR_MAX_DB: f32 = -40.0;
/// How fast the floor creeps up when the room gets a little louder (dB per
/// second), for example a fan or heating turning on.
const FLOOR_RISE_DB_PER_S: f32 = 0.03;
/// A moment counts as activity when this much of the last second was sound,
/// so a single click or bump doesn't reset the quiet clock.
const ACTIVITY_WINDOW_S: f64 = 1.0;
const ACTIVITY_SHARE: f32 = 0.3;
/// Steady playing (for resuming): this much of the last few seconds was sound.
const PLAYING_WINDOW_S: f64 = 3.0;
const PLAYING_SHARE: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Reading {
    pub level_db: f32,
    pub floor_db: f32,
    pub threshold_db: f32,
    /// Seconds since the last real sound (or since listening started).
    pub quiet_seconds: f64,
    /// Sound has been steady for the last few seconds.
    pub playing: bool,
}

pub struct Detector {
    margin_db: f32,
    floor_db: Option<f32>,
    last_t: Option<f64>,
    last_activity: f64,
    /// (time, was it sound) for the last few seconds.
    recent: VecDeque<(f64, bool)>,
}

impl Detector {
    /// `t` is a monotonic clock in seconds, for when listening started.
    pub fn new(sensitivity: Sensitivity, t: f64) -> Self {
        Self {
            margin_db: sensitivity.margin_db(),
            floor_db: None,
            last_t: None,
            last_activity: t,
            recent: VecDeque::new(),
        }
    }

    pub fn set_sensitivity(&mut self, s: Sensitivity) {
        self.margin_db = s.margin_db();
    }

    /// Start the quiet clock over, for example after a manual resume.
    pub fn reset_quiet(&mut self, t: f64) {
        self.last_activity = t;
    }

    pub fn feed(&mut self, t: f64, level: f32) -> Reading {
        let dt = self.last_t.map(|l| (t - l).max(0.0)).unwrap_or(0.0) as f32;
        self.last_t = Some(t);

        let floor = match self.floor_db {
            None => level,
            Some(f) if level < f => f + (level - f) * 0.5,
            // Only background-level readings raise the floor, so playing
            // (however long) is never learned as the room's noise.
            Some(f) if level < f + self.margin_db => f + (level - f).min(FLOOR_RISE_DB_PER_S * dt),
            Some(f) => f,
        }
        .clamp(FLOOR_MIN_DB, FLOOR_MAX_DB);
        self.floor_db = Some(floor);
        let threshold = floor + self.margin_db;
        let sound = level >= threshold;

        self.recent.push_back((t, sound));
        while self
            .recent
            .front()
            .is_some_and(|(at, _)| t - at > PLAYING_WINDOW_S)
        {
            self.recent.pop_front();
        }
        let share = |window: f64| {
            let (n, s) = self
                .recent
                .iter()
                .filter(|(at, _)| t - at <= window)
                .fold((0u32, 0u32), |(n, s), (_, x)| (n + 1, s + *x as u32));
            if n == 0 {
                0.0
            } else {
                s as f32 / n as f32
            }
        };
        if sound && share(ACTIVITY_WINDOW_S) >= ACTIVITY_SHARE {
            self.last_activity = t;
        }
        // Only judge "steady" once there's a full window of readings.
        let full = self
            .recent
            .front()
            .is_some_and(|(at, _)| t - at >= PLAYING_WINDOW_S - 0.25);
        Reading {
            level_db: level,
            floor_db: floor,
            threshold_db: threshold,
            quiet_seconds: (t - self.last_activity).max(0.0),
            playing: full && share(PLAYING_WINDOW_S) >= PLAYING_SHARE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    const ROOM: f32 = -60.0;
    const GUITAR: f32 = -30.0;

    /// Feed `secs` of 100 ms readings; `level(i)` gives each one.
    fn run(d: &mut Detector, t: &mut f64, secs: f64, level: impl Fn(usize) -> f32) -> Reading {
        let mut last = None;
        let n = (secs * 10.0).round() as usize;
        for i in 0..n {
            *t += 0.1;
            last = Some(d.feed(*t, level(i)));
        }
        last.unwrap()
    }

    #[test]
    fn counts_quiet_and_resets_on_playing() {
        let mut t = 0.0;
        let mut d = Detector::new(Sensitivity::Normal, t);
        let r = run(&mut d, &mut t, 5.0, |_| ROOM);
        assert!((r.quiet_seconds - 5.0).abs() < 0.2, "{r:?}");
        assert!(!r.playing);
        // Picked notes: loud attack, decaying, a gap. Mostly over threshold.
        let r = run(
            &mut d,
            &mut t,
            10.0,
            |i| if i % 5 == 4 { ROOM } else { GUITAR },
        );
        assert!(r.quiet_seconds < 0.5, "{r:?}");
        assert!(r.playing, "{r:?}");
        let r = run(&mut d, &mut t, 130.0, |_| ROOM);
        assert!(r.quiet_seconds > 129.0, "{r:?}");
    }

    #[test]
    fn single_clicks_dont_count_as_playing() {
        let mut t = 0.0;
        let mut d = Detector::new(Sensitivity::Normal, t);
        // One 100 ms bump every 5 seconds for a minute.
        let r = run(&mut d, &mut t, 60.0, |i| {
            if i % 50 == 0 {
                GUITAR
            } else {
                ROOM
            }
        });
        assert!(r.quiet_seconds > 59.0, "{r:?}");
        assert!(!r.playing);
    }

    #[test]
    fn floor_follows_a_louder_room_slowly() {
        let mut t = 0.0;
        let mut d = Detector::new(Sensitivity::Normal, t);
        run(&mut d, &mut t, 5.0, |_| ROOM);
        // A fan turns on: 6 dB louder. Not "sound" at Normal (12 dB margin),
        // and the floor drifts up to meet it.
        let r = run(&mut d, &mut t, 300.0, |_| ROOM + 6.0);
        assert!(r.quiet_seconds > 299.0, "{r:?}");
        assert!(r.floor_db > ROOM + 5.0, "{r:?}");
        // Ten minutes of nonstop loud playing doesn't move the floor.
        let r = run(&mut d, &mut t, 600.0, |_| GUITAR);
        assert!(r.floor_db < ROOM + 7.0, "{r:?}");
        assert!(r.playing);
    }

    #[test]
    fn floor_starts_right_even_if_first_reading_is_loud() {
        let mut t = 0.0;
        let mut d = Detector::new(Sensitivity::Normal, t);
        run(&mut d, &mut t, 2.0, |_| GUITAR);
        let r = run(&mut d, &mut t, 2.0, |_| ROOM);
        assert!(r.floor_db < ROOM + 1.0, "floor drops fast: {r:?}");
    }

    #[test]
    fn level_of_full_scale_sine_is_about_minus_3() {
        let s: Vec<f32> = (0..4800)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin())
            .collect();
        assert!((level_db(&s) + 3.0).abs() < 0.1);
        assert_eq!(level_db(&[0.0; 10]), SILENCE_DB);
    }

    #[test]
    fn settings_round_trip_and_clamp() {
        let conn = open_in_memory().unwrap();
        assert_eq!(get_settings(&conn).unwrap(), ListenSettings::default());
        let s = set_settings(
            &conn,
            &ListenSettings {
                pause_after_seconds: 5,
                auto_resume: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.pause_after_seconds, MIN_PAUSE_AFTER_SECONDS);
        assert_eq!(get_settings(&conn).unwrap(), s);
    }
}
