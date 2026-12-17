# Focus on App Open Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show Greene's current focus (a named list of 3–5 practice items) on the Practice screen when the app opens, with plain facts per item, a week split, past focuses and a "getting rusty" line.

**Architecture:** All logic and queries live in `crates/practice-core` (new module `focus.rs`, schema v2), tested with Rust integration tests. The Tauri shell exposes thin commands; Svelte adds a `FocusPanel` on the idle Practice screen, a `FocusEditor` sheet, a past-focus list on Stats, and focus-first ordering in the quick switcher.

**Tech Stack:** Rust (rusqlite, chrono, serde), Tauri 2, Svelte 5 + TypeScript.

**Spec:** `docs/superpowers/specs/2026-12-14-focus-plan-design.md`

## Global Constraints

- No streaks, no nagging copy, no red/warning colouring for stale items, no ranking or re-sorting of focus items: they always show in Greene's order.
- No progress/"done" tracking per item and no "how did it go" prompts.
- One active focus per instrument (`ended_at IS NULL`).
- Rusty: tag has 10+ sessions, none in the last 30 days, not in the active focus; show top 3 by session count. Idle instrument: no session on it in 30+ days.
- Item time uses the existing even-split rule (`stats::primary_shares`): pieces split a segment evenly; technique/concept tags get the full segment time.
- Dark theme only; amber = guitar, blue = piano, green only for Start/save actions; solid surfaces (no vibrancy).
- Repo is public: no personal data in fixtures or tests (use invented titles).
- Every new row has a UUID `id` (or composite key) and `updated_at`/timestamps like the rest of the schema.

## Review Focus

1. **Merging a tag that is in a focus** must move the focus item to the kept tag instead of failing on the foreign key. Test in Task 1.
2. **Deleting a tag that is only in a focus** (never played) must archive it, not fail with a foreign-key error. Test in Task 1.
3. **A focus item never played** shows "not yet", 0 time and no note, with no error. Test in Task 2.
4. **Creating a focus while one is active for that instrument** returns a clear error; the UI offers Finish first. Test in Task 1.
5. **Whitespace-only notes** are skipped when finding an item's latest note; a piano session on a both-instruments tag does not count toward a guitar focus. Tests in Task 2.

---

### Task 1: Schema v2 and focus storage

**Files:**
- Modify: `crates/practice-core/src/schema.sql` (append v2 tables, guarded by `IF NOT EXISTS`)
- Modify: `crates/practice-core/src/db.rs` (`SCHEMA_VERSION = 2`; `if version < 2` applies the focus tables to existing v1 databases)
- Create: `crates/practice-core/src/focus.rs`; register `pub mod focus;` in `lib.rs`
- Modify: `crates/practice-core/src/tags.rs` (`merge_tags`, `delete_or_archive`)
- Test: `crates/practice-core/tests/focus.rs`

**Interfaces:**
- Produces (in `practice_core::focus`):
  - `struct Focus { id: String, name: String, instrument: Option<Instrument>, started_at: String, ended_at: Option<String>, item_ids: Vec<String> }` (Serialize; `item_ids` = current items, ordered, excluding removed)
  - `fn create_focus(conn: &Connection, name: &str, instrument: Option<Instrument>, tag_ids: &[String]) -> Result<String>`
  - `fn active_focus(conn: &Connection, instrument: Instrument) -> Result<Option<Focus>>` (matches `instrument = ?` or `instrument IS NULL`, newest first)
  - `fn rename_focus(conn: &Connection, id: &str, name: &str) -> Result<()>`
  - `fn set_focus_items(conn: &mut Connection, id: &str, tag_ids: &[String]) -> Result<()>` (sets order by index; tags no longer listed get `removed_at = now`; re-added tags get `removed_at = NULL`)
  - `fn finish_focus(conn: &Connection, id: &str) -> Result<()>`
  - `fn past_focuses(conn: &Connection) -> Result<Vec<Focus>>` (ended, newest first)

- [ ] **Step 1: Write failing tests** in `tests/focus.rs`:
  - `create_and_read_active`: create "Blues chops" for guitar with tags A, B, C → `active_focus(Guitar)` has that name and `item_ids == [A,B,C]`; `active_focus(Piano)` is `None`.
  - `second_active_focus_is_refused`: a second `create_focus` for guitar returns `Err(Error::Invalid(_))` whose message contains "already has an active focus".
  - `reorder_and_remove_keeps_history`: `set_focus_items([C,A])` → `item_ids == [C,A]`; row for B still exists with `removed_at` not null (query directly).
  - `finish_moves_to_past`: `finish_focus` → `active_focus(Guitar)` is `None`, `past_focuses()[0].ended_at.is_some()`; then creating a new guitar focus succeeds.
  - `merge_moves_focus_item`: focus holds tag X; `merge_tags(keep=Y, merge=X)` succeeds and `item_ids` contains Y, not X.
  - `delete_focus_only_tag_archives`: tag Z never played, in a focus; `delete_or_archive(Z)` returns `false` and Z is archived.
  - `migrates_v1_database`: create a file DB, set `PRAGMA user_version = 1` after creating only v1 tables (apply v1 schema text minus focus tables, or open then `DROP TABLE focus_items; DROP TABLE focuses; PRAGMA user_version=1`), reopen with `open()` → focus tables exist and `user_version == 2`.

- [ ] **Step 2: Run** `cargo test -p practice-core --test focus` → FAIL (module missing).

- [ ] **Step 3: Implement** the tables exactly as in the spec (`focuses`, `focus_items` with `position`, `added_at`, `removed_at`; add `updated_at` to `focuses`), the migration, and the functions above. In `merge_tags`, inside the transaction and before deleting the tag: `UPDATE OR IGNORE focus_items SET tag_id = keep WHERE tag_id = merge`, then `DELETE FROM focus_items WHERE tag_id = merge`. In `delete_or_archive`, treat a tag present in `focus_items` as used.

- [ ] **Step 4: Run** `cargo test -p practice-core` → all pass (existing tests too).

- [ ] **Step 5: Commit** `git commit -m "Add focus storage (schema v2)"`.

### Task 2: Focus view (facts per item and week split)

**Files:**
- Modify: `crates/practice-core/src/focus.rs`
- Modify: `crates/practice-core/src/stats.rs` (expose a by-tag-id total)
- Test: `crates/practice-core/tests/focus.rs`

**Interfaces:**
- Consumes: Task 1 `Focus`, `active_focus`.
- Produces:
  - `stats::seconds_by_tag_id(conn: &Connection, f: &Filter) -> Result<HashMap<String, f64>>` (same split rule as `by_tag`, keyed by tag id; `by_tag` may be refactored onto it)
  - `focus::FocusItemView { tag_id: String, name: String, kind: String, last_played: Option<String>, seconds_in_focus: f64, last_note: Option<String> }`
  - `focus::FocusView { focus: Focus, items: Vec<FocusItemView>, week_focus_seconds: f64, week_other_seconds: f64 }`
  - `focus::focus_view(conn: &Connection, instrument: Instrument, week_start: DateTime<FixedOffset>) -> Result<Option<FocusView>>`
  - `focus::focus_totals(conn: &Connection, focus_id: &str) -> Result<f64>` (seconds on the focus's items, ever-listed, between `started_at` and `ended_at`/now, for its instrument)

Rules: `seconds_in_focus` counts segments on the focus instrument with `started_at >= focus.started_at`. `last_played` is the latest segment start for the tag on that instrument (any date). `last_note` is the most recent segment note for the tag on that instrument that is non-empty after trim, cut to its first line. Week split: a segment on the instrument since `week_start` counts fully as focus time if any of its tags is a current focus item, otherwise as other (untagged included).

- [ ] **Step 1: Write failing tests:**
  - `view_lists_items_in_order_with_facts`: guitar focus [A,B] started 2026-12-01; segments: A 30 min on 12-02 with note "fix bar 9", A+B 20 min on 12-05, piece C 15 min on 12-05. With `week_start` 12-01: A `seconds_in_focus == 2400` (30 + 10 min), B `== 600`, A `last_note == Some("fix bar 9")`, `week_focus_seconds == 3000`, `week_other_seconds == 900`.
  - `never_played_item`: item D with no segments → `last_played == None`, `seconds_in_focus == 0.0`, `last_note == None`.
  - `blank_notes_skipped`: newer segment note "   " → `last_note` is the older real note.
  - `other_instrument_ignored`: both-instruments tag A played 60 min on piano → guitar view's A time is unchanged.
  - `time_before_focus_start_excluded`: A played 11-20 → not in `seconds_in_focus`, but `last_played` is still 11-20 if that is the latest.
  - `focus_totals_counts_removed_items`: after removing B, `focus_totals` still includes B's time while it was listed.

- [ ] **Step 2: Run** `cargo test -p practice-core --test focus` → new tests FAIL.
- [ ] **Step 3: Implement** the functions above.
- [ ] **Step 4: Run** `cargo test -p practice-core` → PASS.
- [ ] **Step 5: Commit** `git commit -m "Add focus view: per-item facts and week split"`.

### Task 3: Getting rusty and idle instrument

**Files:**
- Modify: `crates/practice-core/src/focus.rs`
- Test: `crates/practice-core/tests/focus.rs`

**Interfaces:**
- Produces:
  - `focus::RustyTag { tag_id: String, name: String, sessions: usize, last_played: String }`
  - `focus::Nudges { rusty: Vec<RustyTag>, idle_instruments: Vec<(Instrument, Option<String>)> }` (second field = last session start, `None` if never)
  - `focus::nudges(conn: &Connection, instrument: Instrument, now: DateTime<FixedOffset>) -> Result<Nudges>`

Rules from Global Constraints. Rusty is for the given instrument, ignores archived and `practice_only` tags, and excludes current active-focus items. Idle lists every instrument other than `instrument` whose last session is 30+ days before `now` and that has at least one session ever (never-played instruments aren't nagged).

- [ ] **Step 1: Write failing tests:** `rusty_needs_ten_sessions_and_thirty_days` (9 sessions → absent; 10 sessions, last 31 days ago → present; 10 sessions, last 29 days ago → absent); `rusty_top_three_by_sessions`; `rusty_excludes_focus_items`; `idle_piano_after_thirty_days`; `never_played_instrument_not_idle`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test -p practice-core` → PASS.
- [ ] **Step 5: Commit** `git commit -m "Add rusty and idle-instrument nudges"`.

### Task 4: Tauri commands and TS API

**Files:**
- Modify: `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs` (register handlers)
- Modify: `app/src/lib/api.ts`

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces commands (each mutating one calls `notify_changed(&app)` like existing commands):
  `focus_view(instrument_name: String, week_start: String) -> Option<FocusView>`, `focus_nudges(instrument_name: String) -> Nudges`, `focus_create(name, instrument_name: Option<String>, tag_ids) -> String`, `focus_rename(id, name)`, `focus_set_items(id, tag_ids)`, `focus_finish(id)`, `focus_past() -> Vec<PastFocus>` where `PastFocus { focus: Focus, seconds: f64 }` (uses `focus_totals`).
- TS: matching types and `api.focusView`, `api.focusNudges`, `api.focusCreate`, `api.focusRename`, `api.focusSetItems`, `api.focusFinish`, `api.focusPast` in the existing `invoke` style (camelCase args).

- [ ] **Step 1:** Add the commands and API functions.
- [ ] **Step 2: Run** `cargo build -p practice-tracker` and `cd app && npm run check` → no errors.
- [ ] **Step 3: Commit** `git commit -m "Expose focus commands to the UI"`.

### Task 5: Focus panel, editor, Stats history and switcher order

**Files:**
- Create: `app/src/components/FocusPanel.svelte`, `app/src/components/FocusEditor.svelte`
- Modify: `app/src/screens/Now.svelte` (render `FocusPanel` above the start controls when no timer is active; pass `instrument` and the start selection `startTags`)
- Modify: `app/src/screens/Stats.svelte` (a "Past focuses" list: name, `Mon D – Mon D`, hours)
- Modify: `app/src/Switcher.svelte` (when the filter is empty, active-focus items for the selected instrument come first, in focus order, then the existing recent order)

**Behaviour (from spec):**
- Header: `Focus: <name>` left; right, muted: `This week: focus 3h10 · other 1h10` (use `minutes()` from `lib/format.ts`).
- One row per item, Greene's order: name, relative last played via `relative()` in `lib/format.ts` (`not yet` when null) in muted grey, time this focus, last note in faint italics truncated with ellipsis. Clicking a row toggles it in `startTags` (selected rows use the instrument accent). Start is the existing green Start button.
- Below the rows, one faint line: `Getting rusty: Name (5 wk) · Name (7 wk) · Piano: idle 3 mo`; clicking a rusty name adds it to `startTags`. Hidden when empty.
- No active focus: a single row with a `Set a focus` button that opens the editor.
- Editor sheet: name field, item list with TagPicker to add, remove buttons, drag (or up/down buttons) to reorder, Save; `Finish focus` (asks "Finish <name>?") then offers `Start a new focus`. Past focuses listed at the bottom.
- Panel refreshes on the existing data-changed event, like the today/week totals in `Now.svelte`.

- [ ] **Step 1:** Build the components and wire them in.
- [ ] **Step 2: Run** `cd app && npm run check && npm run build` → no errors.
- [ ] **Step 3: Verify in the running app** (dev build with a seeded in-memory or temp DB): set a focus of three invented pieces, log two sessions, confirm the panel facts, week split, reorder, finish → appears under Past focuses on Stats, and switcher shows focus items first. Take screenshots into `/mnt/project-files/screenshots/focus/`.
- [ ] **Step 4: Commit** `git commit -m "Show the focus when the app opens"`.
