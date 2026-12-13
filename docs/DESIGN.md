# Design: data model and import

The Tauri app (`app/`) is a thin shell over `crates/practice-core`, which holds all storage,
timer, import and stats logic so it can be tested without a GUI.

## Timer

- The running session is saved to the database after every change (`app_state` table), so
  quitting or a crash never loses it.
- Switching ends the current segment and starts the next at the same instant.
- Segments shorter than 5 seconds (accidental switches) are dropped at stop.
- A heartbeat is recorded every 10 seconds. If the app was unseen for more than 15 minutes
  while the timer ran (sleep, crash), the app asks whether to keep that time.
- Stopping produces a draft that you review (split, merge, retag, adjust minutes) before it
  is saved.

## Stack

- **Tauri 2** app (step 2): Rust core, TypeScript web UI, menu-bar tray icon, global hotkey.
- **SQLite** (via `rusqlite`, bundled) for local storage. Every record has a UUID and
  `updated_at` so a sync layer can be added later.

## Model

Time lives on **segments**. A **session** is a container with one or more segments, so a
medley is one session with a segment per piece.

| Table | Purpose |
| --- | --- |
| `sessions` | instrument, start/end, notes, source (`app` or `andante-import`), `import_key` for idempotent imports |
| `segments` | start/end, `duration_seconds` (active time, excludes pauses), notes, metronome toggle, BPM |
| `tags` + `segment_tags` | many tags per segment. `kind` is piece, technique, concept or other. `practice_only` tags never sync to PersonalSite |
| `attributes` + `attribute_values` | first-class dimensions: Artist, Key, Tuning, Genre, Course, plus any added later |
| `tag_attribute_values` | a tag can hold several values of one attribute (e.g. two artists) |
| `segment_attribute_overrides` | per-segment override, e.g. played in G this time |
| `sync_changes` | queue of edits to push to PersonalSite |
| `import_runs` | audit of each import |

## How time is counted

- A segment's time is **split evenly across the pieces** it is tagged with.
- Technique and concept tags on the same segment (e.g. "Slide") get the segment's full time
  in the by-tag view as an overlay; they don't take a share from the piece.
- A segment with no piece tags splits evenly across all its tags.
- Grouping by an attribute splits each piece's share evenly across its values (or the
  segment's override). Time without a value shows as "Not set", so shares sum to 100%.

## Andante import

- Reads `Title, Duration, Start Date, End Date, Notes`; ignores Mood and Focus.
- Dates have no zone and are read as the Mac's local time.
- Each row becomes a session with one segment tagged with its title. Titles that differ only
  by case, spacing or quote style become one tag automatically.
- `suggest_merges` lists near-duplicates for review (e.g. "Goin Down Slow" / "Going Down
  Slow"). Nothing beyond exact-normalized matches is merged unless accepted, because some
  look-alikes are different pieces ("Going Down Slow" / "Going Down South").
- Importing the same file twice inserts nothing.

## Personal data

This repo is public. Andante exports, the database and notes are gitignored and must never be
committed. The real-export test reads files from paths in `ANDANTE_GUITAR_CSV` and
`ANDANTE_PIANO_CSV` and is skipped when they're unset.
