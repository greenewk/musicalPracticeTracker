//! The microphone: auto-pause, and the replay buffer for clips.
//!
//! While a session runs, one thread keeps the default input device open and
//! turns each ~100 ms of sound into a single loudness number for auto-pause.
//! If "keep the last few minutes" is on, samples also go into an in-memory
//! ring buffer (see `replay`), which is dropped when the session ends.
//! The mic is closed whenever no session is running or you paused by hand.

use crate::replay::Replay;
use crate::{notify_changed, AppState};
use chrono::{DateTime, FixedOffset, Local};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use practice_core::listen::{self, Detector, ListenSettings, Reading};
use practice_core::timer;
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const TICK: Duration = Duration::from_millis(100);
/// After the mic fails to open, wait this long before trying again.
const RETRY: Duration = Duration::from_secs(30);
/// Pure digital silence for this long means macOS is withholding the mic.
const DENIED_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, Serialize)]
pub struct ListenStatus {
    pub listening: bool,
    pub reading: Option<Reading>,
    pub error: Option<String>,
}

pub struct ListenState {
    pub settings: Mutex<ListenSettings>,
    pub status: Mutex<ListenStatus>,
    /// The last few minutes, while a session runs with replay on.
    pub replay: Arc<Mutex<Option<Replay>>>,
    /// A moment of feedback in the menu bar after saving a clip (or failing).
    pub clip_flash: Mutex<Option<(Instant, &'static str)>>,
}

impl ListenState {
    pub fn new(settings: ListenSettings) -> Self {
        Self {
            settings: Mutex::new(settings),
            status: Mutex::new(ListenStatus::default()),
            replay: Arc::new(Mutex::new(None)),
            clip_flash: Mutex::new(None),
        }
    }
}

fn now() -> DateTime<FixedOffset> {
    Local::now().fixed_offset()
}

/// Mic input as a stream of loudness levels. Dropping it closes the mic.
struct Mic {
    _stream: cpal::Stream,
    levels: Receiver<f32>,
    opened: Instant,
    started: Instant,
    heard_anything: bool,
    detector: Detector,
    replay_minutes: i64,
}

fn open_mic(
    settings: &ListenSettings,
    started: Instant,
    replay: &Arc<Mutex<Option<Replay>>>,
) -> Result<Mic, String> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or("No microphone found.")?;
    let config = device
        .default_input_config()
        .map_err(|e| format!("Couldn't read the microphone's settings: {e}"))?;
    let frame = (config.sample_rate() as usize * config.channels() as usize / 10).max(1);
    {
        // Keep what's buffered across a pause, unless the format changed.
        let mut r = replay.lock().unwrap();
        let fits = r.as_ref().is_some_and(|r| {
            r.matches(
                config.sample_rate(),
                config.channels(),
                settings.replay_minutes,
            )
        });
        if !settings.replay_enabled {
            *r = None;
        } else if !fits {
            *r = Some(Replay::new(
                config.sample_rate(),
                config.channels(),
                settings.replay_minutes,
            ));
        }
    }
    let (tx, rx) = channel();
    let rp = replay.clone();
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), frame, tx, rp),
        SampleFormat::I16 => build::<i16>(&device, config.into(), frame, tx, rp),
        SampleFormat::I32 => build::<i32>(&device, config.into(), frame, tx, rp),
        SampleFormat::U16 => build::<u16>(&device, config.into(), frame, tx, rp),
        f => return Err(format!("Unsupported microphone format {f}.")),
    }
    .map_err(|e| format!("Couldn't open the microphone: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Couldn't start the microphone: {e}"))?;
    Ok(Mic {
        _stream: stream,
        levels: rx,
        opened: Instant::now(),
        started,
        heard_anything: false,
        detector: Detector::new(settings.sensitivity, 0.0),
        replay_minutes: settings.replay_minutes,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    frame: usize,
    tx: Sender<f32>,
    replay: Arc<Mutex<Option<Replay>>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut buf: Vec<f32> = Vec::with_capacity(frame);
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            if let Some(r) = replay.lock().unwrap().as_mut() {
                for &x in data {
                    r.push(f32::from_sample(x));
                }
            }
            for &x in data {
                buf.push(f32::from_sample(x));
                if buf.len() >= frame {
                    let _ = tx.send(listen::level_db(&buf));
                    buf.clear();
                }
            }
        },
        |e| eprintln!("microphone: {e}"),
        None,
    )
}

/// Start the background listener. It runs for the life of the app.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut mic: Option<Mic> = None;
        let mut failed_at: Option<Instant> = None;
        let mut was_running = false;
        loop {
            std::thread::sleep(TICK);
            let ls = app.state::<ListenState>();
            let settings = ls.settings.lock().unwrap().clone();
            let session = {
                let st = app.state::<AppState>();
                let db = st.db.lock().unwrap();
                timer::active(&db).ok().flatten()
            };
            let running = session.as_ref().is_some_and(|s| !s.is_paused());
            let auto_paused = session
                .as_ref()
                .is_some_and(|s| s.is_paused() && s.auto_paused);
            let want = (settings.enabled || settings.replay_enabled) && (running || auto_paused);
            // The replay buffer lives for one session (it survives a pause).
            if session.is_none() || !settings.replay_enabled {
                let mut r = ls.replay.lock().unwrap();
                if r.is_some() {
                    *r = None;
                }
            }

            if !want {
                if mic.take().is_some() {
                    *ls.status.lock().unwrap() = ListenStatus::default();
                }
                failed_at = None;
                was_running = running;
                continue;
            }
            if mic.is_none() {
                if failed_at.is_some_and(|t| t.elapsed() < RETRY) {
                    continue;
                }
                match open_mic(&settings, Instant::now(), &ls.replay) {
                    Ok(m) => {
                        mic = Some(m);
                        failed_at = None;
                        let mut s = ls.status.lock().unwrap();
                        s.listening = true;
                        s.error = None;
                    }
                    Err(e) => {
                        failed_at = Some(Instant::now());
                        let mut s = ls.status.lock().unwrap();
                        s.listening = false;
                        s.error = Some(e);
                        continue;
                    }
                }
            }
            // Replay switched on or resized mid-session: reopen to set it up.
            let replay_stale = {
                let r = ls.replay.lock().unwrap();
                settings.replay_enabled && r.is_none()
            };
            if replay_stale
                || mic
                    .as_ref()
                    .is_some_and(|m| m.replay_minutes != settings.replay_minutes)
            {
                mic = None;
                continue;
            }
            let m = mic.as_mut().unwrap();
            m.detector.set_sensitivity(settings.sensitivity);
            let t = m.started.elapsed().as_secs_f64();
            // A pause or resume by hand, or a new session: start counting fresh.
            if running && !was_running {
                m.detector.reset_quiet(t);
            }
            was_running = running;

            let mut reading = None;
            for level in m.levels.try_iter() {
                m.heard_anything |= level > -99.0;
                reading = Some(m.detector.feed(m.started.elapsed().as_secs_f64(), level));
            }
            let denied = !m.heard_anything && m.opened.elapsed() > DENIED_AFTER;
            {
                let mut s = ls.status.lock().unwrap();
                if reading.is_some() {
                    s.reading = reading;
                }
                s.error = denied.then(|| {
                    "The microphone is sending silence. Allow Practice Tracker in System Settings › Privacy & Security › Microphone.".into()
                });
            }
            // Never act on a mic macOS has muted: that would pause every session.
            let Some(r) = reading.filter(|_| m.heard_anything) else {
                continue;
            };

            let changed = {
                let st = app.state::<AppState>();
                let db = st.db.lock().unwrap();
                let n = now();
                if !settings.enabled {
                    false
                } else if running && r.quiet_seconds >= settings.pause_after_seconds as f64 {
                    let since =
                        n - chrono::Duration::milliseconds((r.quiet_seconds * 1000.0) as i64);
                    timer::auto_pause(&db, since, n).ok().flatten().is_some()
                } else if auto_paused && settings.auto_resume && r.playing {
                    let resumed = timer::auto_resume(&db, n).ok().flatten().is_some();
                    if resumed {
                        m.detector.reset_quiet(t);
                        was_running = true;
                    }
                    resumed
                } else {
                    false
                }
            };
            if changed {
                let h = app.clone();
                let _ = app.run_on_main_thread(move || notify_changed(&h));
            }
        }
    });
}
