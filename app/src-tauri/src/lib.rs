//! Tauri shell: menu-bar tray, global hotkey, windows and the commands the
//! web UI calls. All data logic lives in `practice-core`.

mod commands;
mod listen;
mod replay;
mod tray;

use practice_core::settings;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub hotkey: Mutex<String>,
    /// Shortcut that saves the last few minutes as a clip.
    pub clip_hotkey: Mutex<String>,
    /// Unattended time found after sleep or a crash, waiting for the user.
    pub pending_gap: Mutex<Option<practice_core::timer::Gap>>,
}

/// Show the quick switcher, or hide it if it's already up.
pub fn toggle_switcher(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("switcher") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.center();
            let _ = w.show();
            let _ = w.set_focus();
            let _ = w.emit("switcher-opened", ());
        }
    }
}

/// Bring up the main window, optionally on a given screen ("review", "journal", ...).
pub fn show_main(app: &tauri::AppHandle, route: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        if let Some(r) = route {
            let _ = w.emit("navigate", r);
        }
    }
}

/// Tell every window and the tray that timer or data state changed.
pub fn notify_changed(app: &tauri::AppHandle) {
    let _ = app.emit("state-changed", ());
    tray::refresh(app);
}

fn parse_shortcut(accel: &str) -> Result<Shortcut, String> {
    accel
        .parse()
        .map_err(|e| format!("Couldn't read shortcut \"{accel}\": {e}"))
}

/// Register the switcher and save-clip shortcuts (replacing any before).
pub fn register_hotkeys(app: &tauri::AppHandle, switcher: &str, clip: &str) -> Result<(), String> {
    let a = parse_shortcut(switcher)?;
    let b = parse_shortcut(clip)?;
    if a.id() == b.id() {
        return Err("The switcher and save-clip shortcuts must be different.".into());
    }
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.register(a)
        .map_err(|e| format!("Couldn't register \"{switcher}\" (another app may use it): {e}"))?;
    gs.register(b)
        .map_err(|e| format!("Couldn't register \"{clip}\" (another app may use it): {e}"))
}

/// Save the last few minutes, telling the user if it can't.
pub fn save_clip(app: &tauri::AppHandle) {
    if let Err(e) = replay::save(app) {
        replay::flash(app, "Clip not saved");
        let _ = app.emit("clip-failed", e);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let clip = app
                        .try_state::<AppState>()
                        .and_then(|s| parse_shortcut(&s.clip_hotkey.lock().unwrap()).ok());
                    if clip.is_some_and(|c| c.id() == shortcut.id()) {
                        save_clip(app);
                    } else {
                        toggle_switcher(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = practice_core::open(dir.join("practice.db"))
                .map_err(|e| format!("Couldn't open the database: {e}"))?;
            let hotkey = settings::get(&conn, settings::HOTKEY_KEY)
                .ok()
                .flatten()
                .unwrap_or_else(|| settings::DEFAULT_HOTKEY.to_string());
            let clip_hotkey = settings::get(&conn, practice_core::listen::CLIP_HOTKEY_KEY)
                .ok()
                .flatten()
                .unwrap_or_else(|| practice_core::listen::DEFAULT_CLIP_HOTKEY.to_string());
            app.manage(AppState {
                db: Mutex::new(conn),
                hotkey: Mutex::new(hotkey.clone()),
                clip_hotkey: Mutex::new(clip_hotkey.clone()),
                pending_gap: Mutex::new(None),
            });
            let listen_settings = {
                let st = app.state::<AppState>();
                let db = st.db.lock().unwrap();
                practice_core::listen::get_settings(&db).unwrap_or_default()
            };
            app.manage(listen::ListenState::new(listen_settings));

            if let Err(e) = register_hotkeys(app.handle(), &hotkey, &clip_hotkey) {
                eprintln!("{e}");
            }
            tray::create(app.handle())?;
            tray::check_gap_and_heartbeat(app.handle());
            tray::spawn_ticker(app.handle().clone());
            listen::spawn(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // Closing the main window keeps the app (and the timer) in the menu bar.
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                let _ = window.hide();
                api.prevent_close();
            }
            // The switcher disappears when you click away from it.
            WindowEvent::Focused(false) if window.label() == "switcher" => {
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::timer_state,
            commands::timer_start,
            commands::timer_switch,
            commands::timer_retag,
            commands::timer_details,
            commands::timer_pause,
            commands::timer_resume,
            commands::timer_keep_idle,
            commands::timer_stop,
            commands::timer_cancel,
            commands::timer_check_gap,
            commands::timer_drop_gap,
            commands::draft_save,
            commands::draft_discard,
            commands::tags_list,
            commands::tag_create,
            commands::tag_update,
            commands::tag_set_values,
            commands::tag_merge,
            commands::focus_view,
            commands::focus_nudges,
            commands::rusty_hide,
            commands::rusty_unhide,
            commands::focus_create,
            commands::focus_rename,
            commands::focus_set_items,
            commands::focus_finish,
            commands::focus_past,
            commands::tag_delete,
            commands::attributes_list,
            commands::attribute_create,
            commands::journal_list,
            commands::session_add,
            commands::session_replace,
            commands::session_delete,
            commands::stats,
            commands::stats_summary,
            commands::import_preview,
            commands::import_commit,
            commands::export_data,
            commands::hotkey_get,
            commands::hotkey_set,
            commands::listen_settings_get,
            commands::listen_settings_set,
            commands::listen_status,
            commands::clip_hotkey_get,
            commands::clip_hotkey_set,
            commands::clip_save,
            commands::clips_list,
            commands::clip_open,
            commands::switcher_hide,
            commands::main_show,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            // Closing the main window only hides it, so clicking the Dock icon
            // (or opening the app again from Finder) has to bring it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main(app, None);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
