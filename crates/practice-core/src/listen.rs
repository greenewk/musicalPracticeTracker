//! Settings for the two things that watch a running session:
//!
//! - Idle pause: no keyboard or mouse input anywhere on the Mac for a while
//!   pauses the session (the app reads the system's idle time; no mic).
//! - Replay: the mic keeps the last few minutes in memory so you can save
//!   them as a clip. It's the only thing that uses the microphone.

use crate::db::Result;
use crate::settings;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

const SETTINGS_KEY: &str = "listen";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenSettings {
    /// Pause the session when the Mac has been idle for `idle_minutes`.
    pub enabled: bool,
    pub idle_minutes: i64,
    /// Keep the last few minutes in memory so they can be saved as a clip.
    pub replay_enabled: bool,
    pub replay_minutes: i64,
}

impl Default for ListenSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_minutes: 15,
            replay_enabled: true,
            replay_minutes: 5,
        }
    }
}

pub const MIN_IDLE_MINUTES: i64 = 5;
pub const MAX_IDLE_MINUTES: i64 = 60;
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
    s.idle_minutes = s.idle_minutes.clamp(MIN_IDLE_MINUTES, MAX_IDLE_MINUTES);
    s.replay_minutes = s.replay_minutes.clamp(1, MAX_REPLAY_MINUTES);
    settings::set(conn, SETTINGS_KEY, &serde_json::to_string(&s).unwrap())?;
    Ok(s)
}

/// Seconds of idle that pause a session.
pub fn idle_limit_seconds(s: &ListenSettings) -> f64 {
    (s.idle_minutes * 60) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn settings_round_trip_and_clamp() {
        let conn = open_in_memory().unwrap();
        assert_eq!(get_settings(&conn).unwrap(), ListenSettings::default());
        let s = set_settings(
            &conn,
            &ListenSettings {
                idle_minutes: 1,
                replay_minutes: 99,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.idle_minutes, MIN_IDLE_MINUTES);
        assert_eq!(s.replay_minutes, MAX_REPLAY_MINUTES);
        assert_eq!(get_settings(&conn).unwrap(), s);
    }

    #[test]
    fn old_mic_settings_load_with_the_new_default() {
        let conn = open_in_memory().unwrap();
        settings::set(
            &conn,
            SETTINGS_KEY,
            r#"{"enabled":true,"pause_after_seconds":120,"sensitivity":"normal","auto_resume":true,"replay_enabled":false,"replay_minutes":3}"#,
        )
        .unwrap();
        let s = get_settings(&conn).unwrap();
        assert_eq!(s.idle_minutes, 15);
        assert!(!s.replay_enabled);
        assert_eq!(s.replay_minutes, 3);
    }
}
