// Typed wrappers around the Rust commands. Rust argument names in snake_case
// become camelCase keys here; struct fields (Draft, TagPatch) stay snake_case.
import { invoke } from "@tauri-apps/api/core";

export type Instrument = "guitar" | "piano";
export type Kind = "piece" | "technique" | "concept" | "other";

export interface ActiveSegment {
  tag_ids: string[];
  started_at: string;
  ended_at: string | null;
  accumulated_seconds: number;
  running_since: string | null;
  metronome_used: boolean;
  bpm: number | null;
  notes: string | null;
}
export interface ActiveSession {
  instrument: Instrument;
  started_at: string;
  segments: ActiveSegment[];
  notes: string | null;
  last_heartbeat: string;
  /** Paused by the microphone, not by hand. */
  auto_paused?: boolean;
}
export type Sensitivity = "low" | "normal" | "high";
export interface ListenSettings {
  enabled: boolean;
  pause_after_seconds: number;
  sensitivity: Sensitivity;
  auto_resume: boolean;
  replay_enabled: boolean;
  replay_minutes: number;
}
export interface ListenReading {
  level_db: number;
  floor_db: number;
  threshold_db: number;
  quiet_seconds: number;
  playing: boolean;
}
export interface ListenStatus {
  listening: boolean;
  reading: ListenReading | null;
  error: string | null;
}
export interface DraftSegment {
  tag_ids: string[];
  started_at: string;
  ended_at: string;
  duration_seconds: number;
  metronome_used: boolean;
  bpm: number | null;
  notes: string | null;
}
export interface Draft {
  instrument: Instrument;
  notes: string | null;
  segments: DraftSegment[];
}
export interface Gap { from: string; to: string }
export interface TimerState {
  active: ActiveSession | null;
  draft: Draft | null;
  gap: Gap | null;
  now: string;
}
export interface AttributeValueRef { attribute: string; value: string }
export interface TagSummary {
  id: string;
  name: string;
  instrument: Instrument | null;
  kind: Kind;
  practice_only: boolean;
  archived: boolean;
  sessions: number;
  seconds: number;
  last_practiced: string | null;
  values: AttributeValueRef[];
}
export interface TagRef { id: string; name: string; kind: Kind }
export interface SegmentView {
  id: string;
  started_at: string;
  ended_at: string;
  duration_seconds: number;
  notes: string | null;
  metronome_used: boolean;
  bpm: number | null;
  tags: TagRef[];
}
export interface SessionView {
  id: string;
  instrument: Instrument;
  started_at: string;
  ended_at: string;
  notes: string | null;
  source: string;
  duration_seconds: number;
  segments: SegmentView[];
  clips: ClipView[];
}
export interface ClipView {
  id: string;
  instrument: Instrument;
  started_at: string;
  ended_at: string;
  duration_seconds: number;
  path: string;
  session_id: string | null;
  tags: { id: string; name: string; kind: string }[];
}
export interface AttributeView { id: string; name: string; values: string[] }
export interface Total { label: string; seconds: number; share: number }
export interface Summary { seconds: number; sessions: number; days: number }
export type MergeReason = { type: "same_name" } | { type: "similar_spelling"; similarity: number };
export interface MergeSuggestion {
  keep: string;
  merge: string;
  reason: MergeReason;
  keep_sessions: number;
  merge_sessions: number;
}
export interface ImportPreview {
  rows: number;
  minutes: number;
  titles: number;
  first: string | null;
  last: string | null;
  suggestions: MergeSuggestion[];
}
export interface ImportReport {
  rows: number;
  minutes: number;
  inserted: number;
  already_imported: number;
  untitled: number;
  merges_applied: number;
}
export interface TagPatch {
  name?: string;
  kind?: Kind;
  instrument?: Instrument | "";
  practice_only?: boolean;
  archived?: boolean;
}

export interface Focus {
  id: string;
  name: string;
  instrument: Instrument | null;
  started_at: string;
  ended_at: string | null;
  item_ids: string[];
}
export interface FocusItemView {
  tag_id: string;
  name: string;
  kind: string;
  last_played: string | null;
  seconds_in_focus: number;
  last_note: string | null;
}
export interface FocusView {
  focus: Focus;
  items: FocusItemView[];
  week_focus_seconds: number;
  week_other_seconds: number;
}
export interface RustyTag {
  tag_id: string;
  name: string;
  sessions: number;
  last_played: string;
}
export interface HiddenRusty {
  tag_id: string;
  name: string;
  /** When a snooze ends; null means hidden until shown again. */
  until: string | null;
}
export interface Nudges {
  rusty: RustyTag[];
  hidden: HiddenRusty[];
  idle_instruments: [Instrument, string | null][];
}
export interface PastFocus {
  focus: Focus;
  seconds: number;
}

export const api = {
  timerState: () => invoke<TimerState>("timer_state"),
  timerStart: (instrument: Instrument, tagIds: string[]) =>
    invoke<void>("timer_start", { instrumentName: instrument, tagIds }),
  timerSwitch: (tagIds: string[]) => invoke<void>("timer_switch", { tagIds }),
  timerRetag: (tagIds: string[]) => invoke<void>("timer_retag", { tagIds }),
  timerDetails: (metronomeUsed: boolean, bpm: number | null, notes: string | null) =>
    invoke<void>("timer_details", { metronomeUsed, bpm, notes }),
  timerPause: () => invoke<void>("timer_pause"),
  timerResume: () => invoke<void>("timer_resume"),
  timerStop: () => invoke<Draft>("timer_stop"),
  timerCancel: () => invoke<void>("timer_cancel"),
  timerResolveGap: (keep: boolean) => invoke<void>("timer_drop_gap", { keep }),
  draftSave: (draft: Draft) => invoke<string>("draft_save", { draft }),
  draftDiscard: () => invoke<void>("draft_discard"),

  tags: (instrument: Instrument | null, includeArchived = false) =>
    invoke<TagSummary[]>("tags_list", { instrumentName: instrument, includeArchived }),
  tagCreate: (name: string, instrument: Instrument | null, kind: Kind = "piece") =>
    invoke<string>("tag_create", { name, instrumentName: instrument, kindName: kind }),
  tagUpdate: (id: string, patch: TagPatch) => invoke<void>("tag_update", { id, patch }),
  tagSetValues: (id: string, attribute: string, values: string[]) =>
    invoke<void>("tag_set_values", { id, attribute, values }),
  tagMerge: (keepId: string, mergeId: string) => invoke<void>("tag_merge", { keepId, mergeId }),
  tagDelete: (id: string) => invoke<boolean>("tag_delete", { id }),
  focusView: (instrument: Instrument, weekStart: string) =>
    invoke<FocusView | null>("focus_view", { instrumentName: instrument, weekStart }),
  focusNudges: (instrument: Instrument) =>
    invoke<Nudges>("focus_nudges", { instrumentName: instrument }),
  rustyHide: (tagId: string, days: number | null) => invoke<void>("rusty_hide", { tagId, days }),
  rustyUnhide: (tagId: string) => invoke<void>("rusty_unhide", { tagId }),
  focusCreate: (name: string, instrument: Instrument | null, tagIds: string[]) =>
    invoke<string>("focus_create", { name, instrumentName: instrument, tagIds }),
  focusRename: (id: string, name: string) => invoke<void>("focus_rename", { id, name }),
  focusSetItems: (id: string, tagIds: string[]) => invoke<void>("focus_set_items", { id, tagIds }),
  focusFinish: (id: string) => invoke<void>("focus_finish", { id }),
  focusPast: () => invoke<PastFocus[]>("focus_past"),
  attributes: () => invoke<AttributeView[]>("attributes_list"),
  attributeCreate: (name: string) => invoke<string>("attribute_create", { name }),

  journal: (q: { instrument?: Instrument | null; search?: string | null; tagId?: string | null; limit?: number; offset?: number }) =>
    invoke<SessionView[]>("journal_list", {
      instrumentName: q.instrument ?? null,
      search: q.search ?? null,
      tagId: q.tagId ?? null,
      limit: q.limit ?? 50,
      offset: q.offset ?? 0,
    }),
  sessionAdd: (session: Draft) => invoke<string>("session_add", { session }),
  sessionReplace: (id: string, session: Draft) => invoke<void>("session_replace", { id, session }),
  sessionDelete: (id: string) => invoke<void>("session_delete", { id }),

  stats: (groupBy: string, from: string | null, to: string | null, instrument: Instrument | null) =>
    invoke<Total[]>("stats", { groupBy, from, to, instrumentName: instrument }),
  statsSummary: (from: string | null, to: string | null, instrument: Instrument | null) =>
    invoke<Summary>("stats_summary", { from, to, instrumentName: instrument }),

  importPreview: (path: string) => invoke<ImportPreview>("import_preview", { path }),
  importCommit: (path: string, instrument: Instrument, merges: Record<string, string>) =>
    invoke<ImportReport>("import_commit", { path, instrumentName: instrument, merges }),
  exportData: (path: string, format: "csv" | "json") => invoke<number>("export_data", { path, format }),

  hotkeyGet: () => invoke<string>("hotkey_get"),
  hotkeySet: (accelerator: string) => invoke<void>("hotkey_set", { accelerator }),
  listenSettingsGet: () => invoke<ListenSettings>("listen_settings_get"),
  listenSettingsSet: (settings: ListenSettings) => invoke<ListenSettings>("listen_settings_set", { settings }),
  listenStatus: () => invoke<ListenStatus>("listen_status"),
  clipHotkeyGet: () => invoke<string>("clip_hotkey_get"),
  clipHotkeySet: (accelerator: string) => invoke<void>("clip_hotkey_set", { accelerator }),
  /** Saves in the background; the store shows the result. */
  clipSave: () => invoke<void>("clip_save"),
  clipsList: (tagId: string | null) => invoke<ClipView[]>("clips_list", { tagId }),
  clipOpen: (id: string, reveal = false) => invoke<void>("clip_open", { id, reveal }),
  switcherHide: () => invoke<void>("switcher_hide"),
  mainShow: (route: string | null) => invoke<void>("main_show", { route }),
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
