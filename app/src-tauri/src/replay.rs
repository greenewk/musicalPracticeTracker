//! "Save the last few minutes": a rolling buffer of mic audio, in memory
//! only, while a session runs. It's thrown away when the session ends unless
//! you save a clip, which becomes an .m4a in ~/Music/Practice Tracker.

use crate::listen::ListenState;
use crate::{notify_changed, AppState};
use chrono::{DateTime, FixedOffset, Local};
use practice_core::clips::{self, NewClip};
use practice_core::timer;
use rusqlite::params;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

/// Clips are stored at no more than this rate (plenty for practice audio).
const MAX_RATE: u32 = 48_000;

/// Mono 16-bit ring buffer.
pub struct Replay {
    pub rate: u32,
    channels: usize,
    decimate: usize,
    buf: Vec<i16>,
    pos: usize,
    len: usize,
    // Mixing channels down and averaging for the lower rate.
    frame_sum: f32,
    frame_n: usize,
    out_sum: f32,
    out_n: usize,
}

impl Replay {
    pub fn new(device_rate: u32, channels: u16, minutes: i64) -> Self {
        let decimate = (device_rate / MAX_RATE).max(1) as usize;
        let rate = device_rate / decimate as u32;
        let cap = (rate as usize) * 60 * minutes.max(1) as usize;
        Self {
            rate,
            channels: channels.max(1) as usize,
            decimate,
            buf: vec![0; cap],
            pos: 0,
            len: 0,
            frame_sum: 0.0,
            frame_n: 0,
            out_sum: 0.0,
            out_n: 0,
        }
    }

    pub fn matches(&self, device_rate: u32, channels: u16, minutes: i64) -> bool {
        let fresh = Replay::new(device_rate, channels, minutes);
        fresh.rate == self.rate
            && fresh.channels == self.channels
            && fresh.buf.len() == self.buf.len()
    }

    /// One interleaved sample from the device.
    pub fn push(&mut self, x: f32) {
        self.frame_sum += x;
        self.frame_n += 1;
        if self.frame_n < self.channels {
            return;
        }
        self.out_sum += self.frame_sum / self.channels as f32;
        self.out_n += 1;
        self.frame_sum = 0.0;
        self.frame_n = 0;
        if self.out_n < self.decimate {
            return;
        }
        let v = (self.out_sum / self.out_n as f32).clamp(-1.0, 1.0);
        self.out_sum = 0.0;
        self.out_n = 0;
        self.buf[self.pos] = (v * i16::MAX as f32) as i16;
        self.pos = (self.pos + 1) % self.buf.len();
        self.len = (self.len + 1).min(self.buf.len());
    }

    /// Everything held, oldest first.
    pub fn snapshot(&self) -> Vec<i16> {
        let start = (self.pos + self.buf.len() - self.len) % self.buf.len();
        let mut out = Vec::with_capacity(self.len);
        out.extend_from_slice(&self.buf[start..(start + self.len).min(self.buf.len())]);
        if start + self.len > self.buf.len() {
            out.extend_from_slice(&self.buf[..self.pos]);
        }
        out
    }
}

fn write_wav(path: &Path, rate: u32, samples: &[i16]) -> std::io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        f.write_all(&s.to_le_bytes())?;
    }
    f.flush()
}

fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    p
}

/// Encode to AAC with macOS's built-in afconvert; keep the WAV if that fails.
fn encode(wav: &Path, dir: &Path, stem: &str) -> PathBuf {
    let m4a = unique(dir, stem, "m4a");
    let ok = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "m4af", "-d", "aac", "-b", "128000"])
        .arg(wav)
        .arg(&m4a)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        let _ = std::fs::remove_file(wav);
        m4a
    } else {
        let _ = std::fs::remove_file(&m4a);
        let keep = unique(dir, stem, "wav");
        match std::fs::rename(wav, &keep) {
            Ok(()) => keep,
            Err(_) => wav.to_path_buf(),
        }
    }
}

/// Show a word in the menu bar for a few seconds.
pub fn flash(app: &AppHandle, text: &'static str) {
    *app.state::<ListenState>().clip_flash.lock().unwrap() = Some((Instant::now(), text));
    crate::tray::refresh_soon(app);
}

pub fn clips_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let music = app
        .path()
        .audio_dir()
        .map_err(|e| format!("Couldn't find your Music folder: {e}"))?;
    Ok(music.join("Practice Tracker"))
}

fn now() -> DateTime<FixedOffset> {
    Local::now().fixed_offset()
}

/// Save what the buffer holds. Returns at once; the file is written in the
/// background and "clip-saved" (or "clip-failed") is emitted when done.
pub fn save(app: &AppHandle) -> Result<(), String> {
    let ls = app.state::<ListenState>();
    let (rate, samples) = {
        let r = ls.replay.lock().unwrap();
        let r = r.as_ref().ok_or(
            "Clips can be saved while a session is running with “Keep the last few minutes” on.",
        )?;
        (r.rate, r.snapshot())
    };
    if samples.len() < rate as usize {
        return Err("There's less than a second to save yet.".into());
    }
    let end = now();
    let start = end - chrono::Duration::milliseconds(samples.len() as i64 * 1000 / rate as i64);

    let (instrument, tag_ids, tag_names) = {
        let st = app.state::<AppState>();
        let db = st.db.lock().unwrap();
        let s = timer::active(&db)
            .map_err(|e| e.to_string())?
            .ok_or("Start a session to save clips.")?;
        let mut ids: Vec<String> = Vec::new();
        for seg in &s.segments {
            let overlaps = seg.started_at < end && seg.ended_at.is_none_or(|e| e > start);
            if overlaps {
                for t in &seg.tag_ids {
                    if !ids.contains(t) {
                        ids.push(t.clone());
                    }
                }
            }
        }
        let names = ids
            .iter()
            .filter_map(|id| {
                db.query_row("SELECT name FROM tags WHERE id = ?1", params![id], |r| {
                    r.get::<_, String>(0)
                })
                .ok()
            })
            .collect::<Vec<_>>();
        (s.instrument, ids, names)
    };

    let dir = clips_dir(app)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
            let stem = clips::file_stem(start, instrument, &tag_names);
            let wav = dir.join(format!(".saving-{}.wav", std::process::id()));
            write_wav(&wav, rate, &samples).map_err(|e| format!("Couldn't write the clip: {e}"))?;
            let path = encode(&wav, &dir, &stem);
            let path_s = path.to_string_lossy().to_string();
            let st = app.state::<AppState>();
            let db = st.db.lock().unwrap();
            let pending = timer::active(&db).ok().flatten().is_some();
            clips::add_clip(
                &db,
                &NewClip {
                    instrument,
                    started_at: start,
                    ended_at: end,
                    path: &path_s,
                    tag_ids: &tag_ids,
                    pending,
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(path_s)
        })();
        match result {
            Ok(path) => {
                flash(&app, "● Clip saved");
                let _ = app.emit("clip-saved", path);
            }
            Err(e) => {
                flash(&app, "Clip not saved");
                let _ = app.emit("clip-failed", e);
            }
        }
        let h = app.clone();
        let _ = app.run_on_main_thread(move || notify_changed(&h));
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_the_latest_and_mixes_down() {
        // 2 channels at 96 kHz -> mono 48 kHz; 1 minute holds 2,880,000.
        let mut r = Replay::new(96_000, 2, 1);
        assert_eq!(r.rate, 48_000);
        let cap = 48_000 * 60;
        // Each output sample comes from 2 frames x 2 channels = 4 inputs.
        for i in 0..(cap + 10) {
            let v = (i % 100) as f32 / 1000.0;
            for _ in 0..4 {
                r.push(v);
            }
        }
        let s = r.snapshot();
        assert_eq!(s.len(), cap);
        let expect = |i: usize| ((((i % 100) as f32) / 1000.0) * i16::MAX as f32) as i16;
        assert_eq!(s[0], expect(10), "oldest kept is the 11th written");
        assert_eq!(*s.last().unwrap(), expect(cap + 9));
    }

    #[test]
    fn partial_buffer_snapshot() {
        let mut r = Replay::new(48_000, 1, 1);
        for _ in 0..5 {
            r.push(0.5);
        }
        assert_eq!(r.snapshot().len(), 5);
        assert!(r.matches(48_000, 1, 1));
        assert!(!r.matches(48_000, 1, 2));
    }

    #[test]
    fn wav_header_is_right() {
        let dir = std::env::temp_dir().join(format!("replay-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        write_wav(&p, 48_000, &[0, 1, -1, 2]).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(b.len(), 44 + 8);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 48_000);
        assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()), 8);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
