//! Commands the web UI calls through `invoke`. Errors come back as strings
//! the UI can show as they are.

use crate::{notify_changed, register_hotkeys, show_main, AppState};
use chrono::{DateTime, FixedOffset, Local};
use practice_core::andante::{self, ImportReport, MergeSuggestion};
use practice_core::focus::{self, Focus, FocusView, Nudges};
use practice_core::journal::{self, AttributeView, JournalQuery, SessionView, TagSummary};
use practice_core::sessions::{self, NewSegment, NewSession};
use practice_core::stats::{self, Filter, Summary, Total};
use practice_core::tags::{self, TagKind};
use practice_core::timer::{self, ActiveSession, Draft, Gap};
use practice_core::{settings, Instrument};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::{AppHandle, Manager, State};

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now() -> DateTime<FixedOffset> {
    Local::now().fixed_offset()
}

fn instrument(s: &str) -> R<Instrument> {
    Instrument::parse(s).ok_or_else(|| format!("unknown instrument: {s}"))
}

fn opt_instrument(s: Option<String>) -> R<Option<Instrument>> {
    s.filter(|x| !x.is_empty())
        .map(|x| instrument(&x))
        .transpose()
}

fn kind(s: &str) -> R<TagKind> {
    Ok(match s {
        "piece" => TagKind::Piece,
        "technique" => TagKind::Technique,
        "concept" => TagKind::Concept,
        "other" => TagKind::Other,
        _ => return Err(format!("unknown kind: {s}")),
    })
}

fn parse_time(s: &str) -> R<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(s).map_err(|e| format!("bad time {s}: {e}"))
}

// ---------- Timer ----------

#[derive(Serialize)]
pub struct TimerState {
    active: Option<ActiveSession>,
    draft: Option<Draft>,
    gap: Option<Gap>,
    /// Server time, so the UI clock stays in step with the menu bar.
    now: DateTime<FixedOffset>,
}

#[tauri::command]
pub fn timer_state(state: State<AppState>) -> R<TimerState> {
    let db = state.db.lock().unwrap();
    Ok(TimerState {
        active: timer::active(&db).map_err(err)?,
        draft: timer::draft(&db).map_err(err)?,
        gap: *state.pending_gap.lock().unwrap(),
        now: now(),
    })
}

#[tauri::command]
pub fn timer_start(
    app: AppHandle,
    state: State<AppState>,
    instrument_name: String,
    tag_ids: Vec<String>,
) -> R<()> {
    let inst = instrument(&instrument_name)?;
    {
        let db = state.db.lock().unwrap();
        timer::start(&db, inst, tag_ids, now()).map_err(err)?;
        settings::set(&db, "last_instrument", inst.as_str()).map_err(err)?;
    }
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_switch(app: AppHandle, state: State<AppState>, tag_ids: Vec<String>) -> R<()> {
    timer::switch(&state.db.lock().unwrap(), tag_ids, now()).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_retag(app: AppHandle, state: State<AppState>, tag_ids: Vec<String>) -> R<()> {
    timer::retag_current(&state.db.lock().unwrap(), tag_ids).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_details(
    app: AppHandle,
    state: State<AppState>,
    metronome_used: bool,
    bpm: Option<i64>,
    notes: Option<String>,
) -> R<()> {
    timer::set_current_details(&state.db.lock().unwrap(), metronome_used, bpm, notes)
        .map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_pause(app: AppHandle, state: State<AppState>) -> R<()> {
    timer::pause(&state.db.lock().unwrap(), now()).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

/// "I was still playing": undo an idle pause and count the idle time.
#[tauri::command]
pub fn timer_keep_idle(app: AppHandle, state: State<AppState>) -> R<()> {
    timer::keep_idle_time(&state.db.lock().unwrap(), now()).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_resume(app: AppHandle, state: State<AppState>) -> R<()> {
    timer::resume(&state.db.lock().unwrap(), now()).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_stop(app: AppHandle, state: State<AppState>) -> R<Draft> {
    let d = timer::stop(&state.db.lock().unwrap(), now()).map_err(err)?;
    *state.pending_gap.lock().unwrap() = None;
    notify_changed(&app);
    show_main(&app, Some("review"));
    Ok(d)
}

#[tauri::command]
pub fn timer_cancel(app: AppHandle, state: State<AppState>) -> R<()> {
    timer::cancel(&state.db.lock().unwrap()).map_err(err)?;
    *state.pending_gap.lock().unwrap() = None;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn timer_check_gap(state: State<AppState>) -> R<Option<Gap>> {
    Ok(*state.pending_gap.lock().unwrap())
}

/// Resolve unattended time: keep it (count it) or drop it.
#[tauri::command]
pub fn timer_drop_gap(app: AppHandle, state: State<AppState>, keep: bool) -> R<()> {
    let gap = state.pending_gap.lock().unwrap().take();
    if let Some(g) = gap {
        let db = state.db.lock().unwrap();
        if keep {
            timer::heartbeat(&db, now()).map_err(err)?;
        } else {
            timer::drop_gap(
                &db,
                Gap {
                    from: g.from,
                    to: now(),
                },
            )
            .map_err(err)?;
        }
    }
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn draft_save(app: AppHandle, state: State<AppState>, draft: Draft) -> R<String> {
    let id = timer::save_draft(&mut state.db.lock().unwrap(), &draft).map_err(err)?;
    notify_changed(&app);
    Ok(id)
}

#[tauri::command]
pub fn draft_discard(app: AppHandle, state: State<AppState>) -> R<()> {
    timer::discard_draft(&state.db.lock().unwrap()).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

// ---------- Tags and attributes ----------

#[tauri::command]
pub fn tags_list(
    state: State<AppState>,
    instrument_name: Option<String>,
    include_archived: bool,
) -> R<Vec<TagSummary>> {
    journal::tags(
        &state.db.lock().unwrap(),
        opt_instrument(instrument_name)?,
        include_archived,
    )
    .map_err(err)
}

#[tauri::command]
pub fn tag_create(
    app: AppHandle,
    state: State<AppState>,
    name: String,
    instrument_name: Option<String>,
    kind_name: String,
) -> R<String> {
    let id = tags::get_or_create_tag(
        &state.db.lock().unwrap(),
        &name,
        opt_instrument(instrument_name)?,
        kind(&kind_name)?,
    )
    .map_err(err)?;
    notify_changed(&app);
    Ok(id)
}

#[derive(Deserialize)]
pub struct TagPatch {
    name: Option<String>,
    kind: Option<String>,
    /// "guitar", "piano", or "" for both.
    instrument: Option<String>,
    practice_only: Option<bool>,
    archived: Option<bool>,
}

#[tauri::command]
pub fn tag_update(app: AppHandle, state: State<AppState>, id: String, patch: TagPatch) -> R<()> {
    {
        let db = state.db.lock().unwrap();
        if let Some(n) = patch.name {
            tags::rename_tag(&db, &id, &n).map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    "A tag with that name already exists. Use Merge to combine them.".to_string()
                } else {
                    err(e)
                }
            })?;
        }
        if let Some(k) = patch.kind {
            tags::set_kind(&db, &id, kind(&k)?).map_err(err)?;
        }
        if let Some(i) = patch.instrument {
            tags::set_instrument(&db, &id, opt_instrument(Some(i))?).map_err(err)?;
        }
        if let Some(p) = patch.practice_only {
            tags::set_practice_only(&db, &id, p).map_err(err)?;
        }
        if let Some(a) = patch.archived {
            tags::set_archived(&db, &id, a).map_err(err)?;
        }
    }
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn tag_set_values(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    attribute: String,
    values: Vec<String>,
) -> R<()> {
    tags::set_tag_values(&mut state.db.lock().unwrap(), &id, &attribute, &values).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn tag_merge(
    app: AppHandle,
    state: State<AppState>,
    keep_id: String,
    merge_id: String,
) -> R<()> {
    tags::merge_tags(&mut state.db.lock().unwrap(), &keep_id, &merge_id).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

/// Deletes an unused tag, or archives a used one. Returns true if deleted.
#[tauri::command]
pub fn tag_delete(app: AppHandle, state: State<AppState>, id: String) -> R<bool> {
    let deleted = tags::delete_or_archive(&state.db.lock().unwrap(), &id).map_err(err)?;
    notify_changed(&app);
    Ok(deleted)
}

#[tauri::command]
pub fn attributes_list(state: State<AppState>) -> R<Vec<AttributeView>> {
    journal::attributes(&state.db.lock().unwrap()).map_err(err)
}

#[tauri::command]
pub fn attribute_create(app: AppHandle, state: State<AppState>, name: String) -> R<String> {
    let id = tags::create_attribute(&state.db.lock().unwrap(), &name).map_err(err)?;
    notify_changed(&app);
    Ok(id)
}

// ---------- Journal and sessions ----------

#[tauri::command]
pub fn journal_list(
    state: State<AppState>,
    instrument_name: Option<String>,
    search: Option<String>,
    tag_id: Option<String>,
    limit: i64,
    offset: i64,
) -> R<Vec<SessionView>> {
    let q = JournalQuery {
        instrument: opt_instrument(instrument_name)?,
        search,
        tag_id,
        limit,
        offset,
    };
    journal::sessions(&state.db.lock().unwrap(), &q).map_err(err)
}

fn to_new_session(d: &Draft) -> NewSession {
    NewSession {
        instrument: d.instrument,
        notes: d.notes.clone().filter(|n| !n.trim().is_empty()),
        segments: d
            .segments
            .iter()
            .map(|s| NewSegment {
                started_at: s.started_at,
                ended_at: s.ended_at,
                duration_seconds: s.duration_seconds,
                tag_ids: s.tag_ids.clone(),
                notes: s.notes.clone().filter(|n| !n.trim().is_empty()),
                metronome_used: s.metronome_used,
                bpm: s.bpm,
            })
            .collect(),
    }
}

/// Add a session after the fact (forgot to start the timer).
#[tauri::command]
pub fn session_add(app: AppHandle, state: State<AppState>, session: Draft) -> R<String> {
    let id = sessions::add_session(&mut state.db.lock().unwrap(), &to_new_session(&session))
        .map_err(err)?;
    notify_changed(&app);
    Ok(id)
}

#[tauri::command]
pub fn session_replace(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    session: Draft,
) -> R<()> {
    sessions::replace_session(
        &mut state.db.lock().unwrap(),
        &id,
        &to_new_session(&session),
    )
    .map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn session_delete(app: AppHandle, state: State<AppState>, id: String) -> R<()> {
    sessions::delete_session(&state.db.lock().unwrap(), &id).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

// ---------- Stats ----------

/// `group_by` is "tag" or an attribute name such as "Artist" or "Key".
#[tauri::command]
pub fn stats(
    state: State<AppState>,
    group_by: String,
    from: Option<String>,
    to: Option<String>,
    instrument_name: Option<String>,
) -> R<Vec<Total>> {
    let f = filter(from, to, instrument_name)?;
    let db = state.db.lock().unwrap();
    if group_by.eq_ignore_ascii_case("tag") {
        stats::by_tag(&db, &f).map_err(err)
    } else {
        stats::by_attribute(&db, &group_by, &f).map_err(err)
    }
}

/// Total time, sessions and days for a range.
#[tauri::command]
pub fn stats_summary(
    state: State<AppState>,
    from: Option<String>,
    to: Option<String>,
    instrument_name: Option<String>,
) -> R<Summary> {
    let f = filter(from, to, instrument_name)?;
    stats::summary(&state.db.lock().unwrap(), &f).map_err(err)
}

fn filter(from: Option<String>, to: Option<String>, instrument_name: Option<String>) -> R<Filter> {
    Ok(Filter {
        instrument: opt_instrument(instrument_name)?,
        from: from
            .filter(|s| !s.is_empty())
            .map(|s| parse_time(&s))
            .transpose()?,
        to: to
            .filter(|s| !s.is_empty())
            .map(|s| parse_time(&s))
            .transpose()?,
    })
}

// ---------- Andante import ----------

#[derive(Serialize)]
pub struct ImportPreview {
    rows: usize,
    minutes: i64,
    titles: usize,
    first: Option<String>,
    last: Option<String>,
    suggestions: Vec<MergeSuggestion>,
}

#[tauri::command]
pub fn import_preview(path: String) -> R<ImportPreview> {
    let rows = andante::parse_csv(std::fs::File::open(&path).map_err(err)?).map_err(err)?;
    let mut titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
    titles.sort();
    titles.dedup();
    Ok(ImportPreview {
        rows: rows.len(),
        minutes: rows.iter().map(|r| r.duration_minutes).sum(),
        titles: titles.len(),
        first: rows
            .iter()
            .map(|r| r.start)
            .min()
            .map(|d| d.format("%b %-d, %Y").to_string()),
        last: rows
            .iter()
            .map(|r| r.start)
            .max()
            .map(|d| d.format("%b %-d, %Y").to_string()),
        suggestions: andante::suggest_merges(&rows),
    })
}

/// `merges` maps a title to the title it is merged into.
#[tauri::command]
pub fn import_commit(
    app: AppHandle,
    state: State<AppState>,
    path: String,
    instrument_name: String,
    merges: HashMap<String, String>,
) -> R<ImportReport> {
    let rows = andante::parse_csv(std::fs::File::open(&path).map_err(err)?).map_err(err)?;
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or(path.clone());
    let report = andante::import(
        &mut state.db.lock().unwrap(),
        instrument(&instrument_name)?,
        &name,
        &rows,
        &merges,
    )
    .map_err(err)?;
    notify_changed(&app);
    Ok(report)
}

// ---------- Export ----------

/// `format` is "csv" or "json". Returns the number of rows (CSV) or 0.
#[tauri::command]
pub fn export_data(state: State<AppState>, path: String, format: String) -> R<usize> {
    let file = std::fs::File::create(&path).map_err(err)?;
    let db = state.db.lock().unwrap();
    match format.as_str() {
        "csv" => practice_core::export::csv(&db, file).map_err(err),
        "json" => practice_core::export::json(&db, file)
            .map(|_| 0)
            .map_err(err),
        _ => Err(format!("unknown format: {format}")),
    }
}

// ---------- Settings and windows ----------

#[tauri::command]
pub fn hotkey_get(state: State<AppState>) -> R<String> {
    Ok(state.hotkey.lock().unwrap().clone())
}

#[tauri::command]
pub fn hotkey_set(app: AppHandle, state: State<AppState>, accelerator: String) -> R<()> {
    let old = state.hotkey.lock().unwrap().clone();
    let clip = state.clip_hotkey.lock().unwrap().clone();
    if let Err(e) = register_hotkeys(&app, &accelerator, &clip) {
        let _ = register_hotkeys(&app, &old, &clip);
        return Err(e);
    }
    settings::set(
        &state.db.lock().unwrap(),
        settings::HOTKEY_KEY,
        &accelerator,
    )
    .map_err(err)?;
    *state.hotkey.lock().unwrap() = accelerator;
    Ok(())
}

#[tauri::command]
pub fn switcher_hide(app: AppHandle) -> R<()> {
    if let Some(w) = app.get_webview_window("switcher") {
        w.hide().map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn main_show(app: AppHandle, route: Option<String>) -> R<()> {
    show_main(&app, route.as_deref());
    Ok(())
}

// ---------- Focus ----------

#[derive(Serialize)]
pub struct PastFocus {
    focus: Focus,
    seconds: f64,
}

#[tauri::command]
pub fn focus_view(
    state: State<AppState>,
    instrument_name: String,
    week_start: String,
) -> R<Option<FocusView>> {
    let inst = instrument(&instrument_name)?;
    let week = parse_time(&week_start)?;
    focus::focus_view(&state.db.lock().unwrap(), inst, week).map_err(err)
}

#[tauri::command]
pub fn focus_nudges(state: State<AppState>, instrument_name: String) -> R<Nudges> {
    let inst = instrument(&instrument_name)?;
    focus::nudges(&state.db.lock().unwrap(), inst, now()).map_err(err)
}

/// Take a tag off "getting rusty": for `days` days, or for good when `None`.
#[tauri::command]
pub fn rusty_hide(
    app: AppHandle,
    state: State<AppState>,
    tag_id: String,
    days: Option<i64>,
) -> R<()> {
    let until = days.map(|d| now() + chrono::Duration::days(d));
    focus::hide_rusty(&state.db.lock().unwrap(), &tag_id, until).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn rusty_unhide(app: AppHandle, state: State<AppState>, tag_id: String) -> R<()> {
    focus::unhide_rusty(&state.db.lock().unwrap(), &tag_id).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn focus_create(
    app: AppHandle,
    state: State<AppState>,
    name: String,
    instrument_name: Option<String>,
    tag_ids: Vec<String>,
) -> R<String> {
    let inst = opt_instrument(instrument_name)?;
    let id = focus::create_focus(&state.db.lock().unwrap(), &name, inst, &tag_ids).map_err(err)?;
    notify_changed(&app);
    Ok(id)
}

#[tauri::command]
pub fn focus_rename(app: AppHandle, state: State<AppState>, id: String, name: String) -> R<()> {
    focus::rename_focus(&state.db.lock().unwrap(), &id, &name).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn focus_set_items(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    tag_ids: Vec<String>,
) -> R<()> {
    focus::set_focus_items(&mut state.db.lock().unwrap(), &id, &tag_ids).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn focus_finish(app: AppHandle, state: State<AppState>, id: String) -> R<()> {
    focus::finish_focus(&state.db.lock().unwrap(), &id).map_err(err)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn focus_past(state: State<AppState>) -> R<Vec<PastFocus>> {
    let conn = state.db.lock().unwrap();
    focus::past_focuses(&conn)
        .map_err(err)?
        .into_iter()
        .map(|f| {
            let seconds = focus::focus_totals(&conn, &f.id).map_err(err)?;
            Ok(PastFocus { focus: f, seconds })
        })
        .collect()
}

// ---------- Auto-pause (microphone) ----------

#[tauri::command]
pub fn listen_settings_get(
    listen: State<crate::listen::ListenState>,
) -> practice_core::listen::ListenSettings {
    listen.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn listen_settings_set(
    state: State<AppState>,
    listen: State<crate::listen::ListenState>,
    settings: practice_core::listen::ListenSettings,
) -> R<practice_core::listen::ListenSettings> {
    let saved =
        practice_core::listen::set_settings(&state.db.lock().unwrap(), &settings).map_err(err)?;
    *listen.settings.lock().unwrap() = saved.clone();
    Ok(saved)
}

#[tauri::command]
pub fn listen_status(listen: State<crate::listen::ListenState>) -> crate::listen::ListenStatus {
    listen.status.lock().unwrap().clone()
}

// ---------- Clips ("save the last few minutes") ----------

#[tauri::command]
pub fn clip_hotkey_get(state: State<AppState>) -> String {
    state.clip_hotkey.lock().unwrap().clone()
}

#[tauri::command]
pub fn clip_hotkey_set(app: AppHandle, state: State<AppState>, accelerator: String) -> R<()> {
    let old = state.clip_hotkey.lock().unwrap().clone();
    let switcher = state.hotkey.lock().unwrap().clone();
    if let Err(e) = register_hotkeys(&app, &switcher, &accelerator) {
        let _ = register_hotkeys(&app, &switcher, &old);
        return Err(e);
    }
    settings::set(
        &state.db.lock().unwrap(),
        practice_core::listen::CLIP_HOTKEY_KEY,
        &accelerator,
    )
    .map_err(err)?;
    *state.clip_hotkey.lock().unwrap() = accelerator;
    Ok(())
}

/// Saves in the background; listen for "clip-saved" / "clip-failed".
#[tauri::command]
pub fn clip_save(app: AppHandle) -> R<()> {
    crate::replay::save(&app)
}

#[tauri::command]
pub fn clips_list(
    state: State<AppState>,
    tag_id: Option<String>,
) -> R<Vec<practice_core::clips::ClipView>> {
    practice_core::clips::list(
        &state.db.lock().unwrap(),
        &practice_core::clips::ClipQuery {
            tag_id,
            ..Default::default()
        },
    )
    .map_err(err)
}

/// Play a clip in the default app, or show it in Finder.
#[tauri::command]
pub fn clip_open(state: State<AppState>, id: String, reveal: bool) -> R<()> {
    let clip = practice_core::clips::list(
        &state.db.lock().unwrap(),
        &practice_core::clips::ClipQuery {
            id: Some(id),
            ..Default::default()
        },
    )
    .map_err(err)?
    .pop()
    .ok_or("That clip is gone.")?;
    if !std::path::Path::new(&clip.path).exists() {
        return Err(format!("The file was moved or deleted: {}", clip.path));
    }
    let mut cmd = std::process::Command::new("/usr/bin/open");
    if reveal {
        cmd.arg("-R");
    }
    cmd.arg(&clip.path).status().map_err(err)?;
    Ok(())
}
