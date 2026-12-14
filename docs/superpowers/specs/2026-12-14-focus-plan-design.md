# Focus: what to practice when the app opens

Date: 2026-12-14 · Status: proposed, awaiting Greene's approval

## Why

Greene keeps a rotation of 3–5 pieces or efforts in a paper notebook, chosen to
serve a goal (now: "shore up my Gary Davis chops, get these comfortable and
setlist-able"). When that goal feels met, a new focus begins (next: jazz, with
Rolly Brown's chord theory lessons, CAGED, standards and ii-V-Is). Greene has
noticed vacillating this year. On a given day Greene plays a few of the items,
chosen by feel. The app should move the notebook list into the tracker and put
it in front of Greene on open, with plain facts beside each item. Greene does
the deciding.

## Goals

- A named **focus** holding a short, ordered list of items (any tag: piece,
  technique, concept, lesson).
- On open (Practice screen, no timer running), the focus is the first thing
  shown, with facts per item; one click on items + Start begins a session.
- A quiet week split: time on focus items vs everything else.
- Past focuses are kept with dates and hours.
- A small secondary line for "getting rusty" pieces and an idle instrument.

## Non-goals

- Progress tracking or "done" criteria per item (Greene: "I can handle the
  feelings and priorities myself").
- Prompts about how a session felt; ratings of any kind.
- The app choosing, ranking or re-sorting what to play.
- PersonalSite sync of focuses (possible later: copy a focus over as a setlist).

## Anti-goals

- Anything that nags, scolds or makes a diversion feel like failure. No
  streaks, no red badges, no "you skipped X".

## Approaches considered

- **A. Focus list stored in the tracker (chosen by Greene).** New focus
  entity with items and dates; works offline now; past focuses become history.
- B. Focus as a PersonalSite setlist read by the tracker. One home, but blocked
  on the unbuilt site link and Mac mini auth.
- C. A "pinned" flag on tags. Simplest, but no focus name and no history.

## Design

### Data (new schema version)

```sql
CREATE TABLE focuses (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,                 -- "Gary Davis chops"
  instrument TEXT CHECK (instrument IS NULL OR instrument IN ('guitar','piano')),
  started_at TEXT NOT NULL,
  ended_at TEXT,                      -- NULL = active
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE TABLE focus_items (
  focus_id TEXT NOT NULL REFERENCES focuses(id) ON DELETE CASCADE,
  tag_id   TEXT NOT NULL REFERENCES tags(id) ON DELETE RESTRICT,
  position INTEGER NOT NULL,
  added_at TEXT NOT NULL,
  removed_at TEXT,                    -- kept for history when dropped mid-focus
  PRIMARY KEY (focus_id, tag_id)
);
```

UUIDs and `updated_at` as elsewhere, so sync can be added later.

### Open screen (Practice, idle)

```
Focus: Gary Davis chops        this week: focus 3h10 · other 1h10
  C Rag               2 days ago   4h50   "clean up bar 9 bass"
  Slow Drag           6 days ago   2h05
  Devil's Dream       yesterday    3h20
  Make Believe Stunt  9 days ago   1h40
  Hesitation Blues    3 days ago   2h30
                                            [Start]   Edit focus
Getting rusty: Cocaine Blues (5 wk) · Candy Man (7 wk) · Piano: idle 3 mo
```

Per item: when last played, time on it since the focus started (existing
even-split rule for multi-piece segments), and the most recent non-empty
segment note for that tag, truncated to one line. Items stay in Greene's
order; nothing is coloured or re-sorted by age.

Clicking items toggles them into the start selection (same tags the existing
TagPicker produces); Start runs the timer with them. Starting something
outside the focus works exactly as today. The focus panel hides while a timer
runs.

### Editing

"Edit focus" opens a sheet: rename, add items (TagPicker), remove, drag to
reorder, and **Finish focus** (sets `ended_at`), then offers "Start a new
focus". With no focus, the panel shows one line: "Set a focus" button.

Past focuses: a list (name, dates, total hours on its items while active) in
the sheet and on the Stats screen.

### Getting rusty / idle line

Tags with 10+ sessions and none in the last 30 days, top 3 by session count,
excluding current focus items. Instrument idle: no session on the other
instrument in 30+ days. Clicking a rusty piece adds it to the start selection.

## Calls made by Claude (Greene can override)

- One active focus per instrument; the panel shows the focus for the
  instrument selected on the Practice screen.
- No hard cap on items (3–5 is Greene's habit, not a rule).
- Removing an item mid-focus keeps its history (`removed_at`).
- Rusty thresholds: 10+ sessions, 30+ days untouched; idle instrument 30+ days.
- Focus items are listed first in the global-hotkey quick switcher when the
  filter is empty.

## Left to the builder

Exact styling within the existing dark theme (amber guitar / blue piano,
green for Start), query shapes, and test layout. Core logic and queries live in
`practice-core` with Rust tests; UI in Svelte.
