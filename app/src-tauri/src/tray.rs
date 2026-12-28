//! The menu-bar item: shows what's running and for how long, with controls.

use crate::{notify_changed, show_main, toggle_switcher, AppState};
use chrono::Local;
use practice_core::timer::{self, ActiveSession};
use practice_core::Instrument;
use rusqlite::{params, Connection};
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

const TRAY_ID: &str = "main";

pub struct TrayItems {
    status: MenuItem<Wry>,
    switch: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    save_clip: MenuItem<Wry>,
    start_guitar: MenuItem<Wry>,
    start_piano: MenuItem<Wry>,
}

pub struct TrayState(pub Mutex<TrayItems>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Not practicing", false, None::<&str>)?;
    let switch = MenuItem::with_id(app, "switch", "Start practicing…", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", false, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop and review", false, None::<&str>)?;
    let save_clip = MenuItem::with_id(
        app,
        "save_clip",
        "Save the last few minutes",
        false,
        None::<&str>,
    )?;
    let start_guitar = MenuItem::with_id(
        app,
        "start_guitar",
        "Start guitar, untagged",
        true,
        None::<&str>,
    )?;
    let start_piano = MenuItem::with_id(
        app,
        "start_piano",
        "Start piano, untagged",
        true,
        None::<&str>,
    )?;
    let journal = MenuItem::with_id(app, "journal", "Open journal", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Practice Tracker", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &sep1,
            &switch,
            &start_guitar,
            &start_piano,
            &pause,
            &stop,
            &save_clip,
            &sep2,
            &journal,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(Image::from_bytes(include_bytes!("../icons/tray@2x.png"))?)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let now = Local::now().fixed_offset();
            let state = app.state::<AppState>();
            match event.id().as_ref() {
                "switch" => toggle_switcher(app),
                "start_guitar" | "start_piano" => {
                    let instrument = if event.id().as_ref() == "start_piano" {
                        Instrument::Piano
                    } else {
                        Instrument::Guitar
                    };
                    let _ = timer::start(&state.db.lock().unwrap(), instrument, vec![], now);
                    notify_changed(app);
                }
                "pause" => {
                    let db = state.db.lock().unwrap();
                    let paused = timer::active(&db).ok().flatten().map(|s| s.is_paused());
                    let _ = match paused {
                        Some(true) => timer::resume(&db, now).map(|_| ()),
                        Some(false) => timer::pause(&db, now).map(|_| ()),
                        None => Ok(()),
                    };
                    drop(db);
                    notify_changed(app);
                }
                "stop" => {
                    let stopped = timer::stop(&state.db.lock().unwrap(), now).is_ok();
                    notify_changed(app);
                    if stopped {
                        show_main(app, Some("review"));
                    }
                }
                "save_clip" => crate::save_clip(app),
                "journal" => show_main(app, Some("journal")),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .build(app)?;

    app.manage(TrayState(Mutex::new(TrayItems {
        status,
        switch,
        pause,
        stop,
        save_clip,
        start_guitar,
        start_piano,
    })));
    refresh(app);
    Ok(())
}

fn tag_names(conn: &Connection, ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for id in ids {
        if let Ok(name) = conn.query_row("SELECT name FROM tags WHERE id = ?1", params![id], |r| {
            r.get::<_, String>(0)
        }) {
            out.push(name);
        }
    }
    out
}

pub fn clock(seconds: i64) -> String {
    let (h, m, s) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn label(conn: &Connection, s: &ActiveSession) -> String {
    let names = tag_names(conn, &s.current().tag_ids);
    if names.is_empty() {
        "Untagged".into()
    } else {
        names.join(" + ")
    }
}

/// Most characters of the piece name shown next to the menu-bar clock.
const MENU_BAR_NAME_CHARS: usize = 12;

fn shorten(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Update the tray title and menu from the current timer state.
pub fn refresh(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Some(items) = app.try_state::<TrayState>() else {
        return;
    };
    let now = Local::now().fixed_offset();
    let (title, status, paused, running) = {
        let db = state.db.lock().unwrap();
        match timer::active(&db).ok().flatten() {
            Some(s) => {
                let name = label(&db, &s);
                let seg = clock(s.current().elapsed_seconds(now));
                let total = clock(s.elapsed_seconds(now));
                let p = s.is_paused();
                // Keep the menu-bar title short: macOS drops a status item
                // that doesn't fit beside the notch and the open app's menus.
                // The full name is in the tooltip and the menu.
                // An idle pause says so loudly, in case you're still playing.
                let title = if s.auto_paused {
                    format!("⏸ PAUSED (idle) {seg}")
                } else {
                    format!(
                        "{}{} {seg}",
                        if p { "⏸ " } else { "" },
                        shorten(&name, MENU_BAR_NAME_CHARS)
                    )
                };
                (
                    Some(title),
                    format!(
                        "{name} · {seg} (session {total}){}",
                        if s.auto_paused {
                            " · paused, no keyboard or mouse input"
                        } else {
                            ""
                        }
                    ),
                    p,
                    true,
                )
            }
            None => (None, "Not practicing".to_string(), false, false),
        }
    };
    // Replay buffer: label the menu item, and flash the title after a save.
    let (replay_on, replay_minutes, flash) = match app.try_state::<crate::listen::ListenState>() {
        Some(ls) => {
            let st = ls.settings.lock().unwrap();
            let flash = ls
                .clip_flash
                .lock()
                .unwrap()
                .filter(|(t, _)| t.elapsed() < Duration::from_secs(3))
                .map(|(_, text)| text.to_string());
            (st.replay_enabled, st.replay_minutes, flash)
        }
        None => (false, 5, None),
    };
    let title = flash.or(title);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_title(title.as_deref());
        let _ = tray.set_tooltip(Some(&status));
    }
    let items = items.0.lock().unwrap();
    let _ = items.status.set_text(&status);
    let _ = items.switch.set_text(if running {
        "Switch to…"
    } else {
        "Start practicing…"
    });
    let _ = items
        .pause
        .set_text(if paused { "Resume" } else { "Pause" });
    let _ = items.pause.set_enabled(running);
    let _ = items.stop.set_enabled(running);
    let _ = items.save_clip.set_text(format!(
        "Save the last {replay_minutes} minute{}",
        if replay_minutes == 1 { "" } else { "s" }
    ));
    let _ = items.save_clip.set_enabled(running && replay_on);
    let _ = items.start_guitar.set_enabled(!running);
    let _ = items.start_piano.set_enabled(!running);
}

/// Refresh from any thread, on the main thread.
pub fn refresh_soon(app: &AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || refresh(&h));
}

/// Tick once a second to keep the menu-bar clock current, and record a
/// heartbeat every 30 seconds for crash and sleep recovery.
pub fn spawn_ticker(app: AppHandle) {
    std::thread::spawn(move || {
        let mut n: u64 = 0;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            n += 1;
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || refresh(&handle));
            if n.is_multiple_of(10) {
                check_gap_and_heartbeat(&app);
            }
        }
    });
}

/// If the timer ran unattended (sleep, crash), hold the heartbeat and ask the
/// user whether to keep that time. Otherwise record that we're alive.
pub fn check_gap_and_heartbeat(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.pending_gap.lock().unwrap().is_some() {
        return;
    }
    let now = Local::now().fixed_offset();
    let gap = {
        let db = state.db.lock().unwrap();
        match timer::check_gap(&db, now).ok().flatten() {
            Some(g) => Some(g),
            None => {
                let _ = timer::heartbeat(&db, now);
                None
            }
        }
    };
    if let Some(g) = gap {
        *state.pending_gap.lock().unwrap() = Some(g);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            notify_changed(&handle);
            show_main(&handle, Some("timer"));
        });
    }
}
