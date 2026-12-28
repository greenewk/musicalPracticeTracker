//! Watching a running session: idle pause, and the mic for clips.
//!
//! - Idle pause reads how long since the last keyboard or mouse input
//!   anywhere on the Mac. It never touches the microphone.
//! - The microphone is open only while a session is running (not paused)
//!   with "keep the last few minutes" on. Samples go into an in-memory ring
//!   buffer (see `replay`), which is dropped when the session ends.

use crate::replay::Replay;
use crate::{notify_changed, show_main, AppState};
use chrono::{DateTime, FixedOffset, Local};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use practice_core::listen::{self, ListenSettings};
use practice_core::timer;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const TICK: Duration = Duration::from_millis(500);
/// How often to check the system idle time.
const IDLE_CHECK: Duration = Duration::from_secs(5);
/// After the mic fails to open, wait this long before trying again.
const RETRY: Duration = Duration::from_secs(30);
/// Pure digital silence for this long means macOS is withholding the mic.
const DENIED_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, Serialize)]
pub struct ListenStatus {
    /// The mic is open for clips.
    pub listening: bool,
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

/// Seconds since the last keyboard, mouse or trackpad input on this Mac.
#[cfg(target_os = "macos")]
pub fn system_idle_seconds() -> Option<f64> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    }
    // kCGEventSourceStateCombinedSessionState, kCGAnyInputEventType
    let s = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
    s.is_finite().then_some(s.max(0.0))
}

#[cfg(not(target_os = "macos"))]
pub fn system_idle_seconds() -> Option<f64> {
    None
}

/// The open microphone. Dropping it closes the mic.
struct Mic {
    _stream: cpal::Stream,
    heard: Arc<AtomicBool>,
    opened: Instant,
    replay_minutes: i64,
}

fn open_mic(settings: &ListenSettings, replay: &Arc<Mutex<Option<Replay>>>) -> Result<Mic, String> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or("No microphone found.")?;
    let config = device
        .default_input_config()
        .map_err(|e| format!("Couldn't read the microphone's settings: {e}"))?;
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
        if !fits {
            *r = Some(Replay::new(
                config.sample_rate(),
                config.channels(),
                settings.replay_minutes,
            ));
        }
    }
    let heard = Arc::new(AtomicBool::new(false));
    let (h, rp) = (heard.clone(), replay.clone());
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.into(), h, rp),
        SampleFormat::I16 => build::<i16>(&device, config.into(), h, rp),
        SampleFormat::I32 => build::<i32>(&device, config.into(), h, rp),
        SampleFormat::U16 => build::<u16>(&device, config.into(), h, rp),
        f => return Err(format!("Unsupported microphone format {f}.")),
    }
    .map_err(|e| format!("Couldn't open the microphone: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Couldn't start the microphone: {e}"))?;
    Ok(Mic {
        _stream: stream,
        heard,
        opened: Instant::now(),
        replay_minutes: settings.replay_minutes,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    heard: Arc<AtomicBool>,
    replay: Arc<Mutex<Option<Replay>>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let mut any = false;
            if let Some(r) = replay.lock().unwrap().as_mut() {
                for &x in data {
                    let v = f32::from_sample(x);
                    any |= v != 0.0;
                    r.push(v);
                }
            }
            if any {
                heard.store(true, Ordering::Relaxed);
            }
        },
        |e| eprintln!("microphone: {e}"),
        None,
    )
}

/// Pause the running session if the Mac has been idle too long, and bring
/// the window forward so the pause is hard to miss.
fn check_idle(app: &AppHandle, settings: &ListenSettings) {
    if !settings.enabled {
        return;
    }
    let st = app.state::<AppState>();
    // Sleep and crashes are handled by the gap check; don't race it.
    if st.pending_gap.lock().unwrap().is_some() {
        return;
    }
    let Some(idle) = system_idle_seconds() else {
        return;
    };
    if idle < listen::idle_limit_seconds(settings) {
        return;
    }
    let paused = {
        let db = st.db.lock().unwrap();
        let n = now();
        let since = n - chrono::Duration::milliseconds((idle * 1000.0) as i64);
        timer::auto_pause(&db, since, n).ok().flatten().is_some()
    };
    if paused {
        let h = app.clone();
        let _ = app.run_on_main_thread(move || {
            notify_changed(&h);
            show_main(&h, Some("timer"));
        });
    }
}

/// Start the background watcher. It runs for the life of the app.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut mic: Option<Mic> = None;
        let mut failed_at: Option<Instant> = None;
        let mut last_idle_check = Instant::now();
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

            if running && last_idle_check.elapsed() >= IDLE_CHECK {
                last_idle_check = Instant::now();
                check_idle(&app, &settings);
            }

            // The replay buffer lives for one session (it survives a pause).
            if session.is_none() || !settings.replay_enabled {
                ls.replay.lock().unwrap().take();
            }
            let want = settings.replay_enabled && running;
            if !want
                || mic
                    .as_ref()
                    .is_some_and(|m| m.replay_minutes != settings.replay_minutes)
            {
                if mic.take().is_some() {
                    *ls.status.lock().unwrap() = ListenStatus::default();
                }
                if !want {
                    failed_at = None;
                }
                continue;
            }
            if mic.is_none() {
                if failed_at.is_some_and(|t| t.elapsed() < RETRY) {
                    continue;
                }
                match open_mic(&settings, &ls.replay) {
                    Ok(m) => {
                        mic = Some(m);
                        failed_at = None;
                        *ls.status.lock().unwrap() = ListenStatus {
                            listening: true,
                            error: None,
                        };
                    }
                    Err(e) => {
                        failed_at = Some(Instant::now());
                        *ls.status.lock().unwrap() = ListenStatus {
                            listening: false,
                            error: Some(e),
                        };
                        continue;
                    }
                }
            }
            let m = mic.as_ref().unwrap();
            let denied = !m.heard.load(Ordering::Relaxed) && m.opened.elapsed() > DENIED_AFTER;
            ls.status.lock().unwrap().error = denied.then(|| {
                "The microphone is sending silence, so clips would be empty. Allow Practice Tracker in System Settings › Privacy & Security › Microphone.".into()
            });
        }
    });
}
