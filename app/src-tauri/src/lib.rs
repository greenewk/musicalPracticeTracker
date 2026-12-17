//! Tauri shell: menu-bar tray, global hotkey, windows and the commands the
//! web UI calls. All data logic lives in `practice-core`.

mod commands;
mod listen;
mod tray;

use practice_core::settings;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub hotkey: Mutex<String>,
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

pub fn register_hotkey(app: &tauri::AppHandle, accel: &str) -> Result<(), String> {
    let shortcut: Shortcut = accel
        .parse()
        .map_err(|e| format!("Couldn't read shortcut \"{accel}\": {e}"))?;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.register(shortcut)
        .map_err(|e| format!("Couldn't register \"{accel}\" (another app may use it): {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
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
            app.manage(AppState {
                db: Mutex::new(conn),
                hotkey: Mutex::new(hotkey.clone()),
                pending_gap: Mutex::new(None),
            });
            let listen_settings = {
                let st = app.state::<AppState>();
                let db = st.db.lock().unwrap();
                practice_core::listen::get_settings(&db).unwrap_or_default()
            };
            app.manage(listen::ListenState::new(listen_settings));

            if let Err(e) = register_hotkey(app.handle(), &hotkey) {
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
