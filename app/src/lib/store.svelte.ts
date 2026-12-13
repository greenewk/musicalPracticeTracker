// Shared state for both windows: timer, tags, and a 1-second tick for clocks.
import { listen } from "@tauri-apps/api/event";
import { api, type ActiveSegment, type TagSummary, type TimerState } from "./api";

export const store = $state({
  timer: null as TimerState | null,
  tags: [] as TagSummary[],
  /** Server clock minus local clock, in ms. */
  skew: 0,
  tick: Date.now(),
  error: "" as string,
});

let started = false;

export async function refresh() {
  try {
    const [timer, tags] = await Promise.all([api.timerState(), api.tags(null, true)]);
    store.timer = timer;
    store.skew = new Date(timer.now).getTime() - Date.now();
    store.tags = tags;
  } catch (e) {
    store.error = String(e);
  }
}

export function startStore() {
  if (started) return;
  started = true;
  refresh();
  listen("state-changed", () => refresh());
  setInterval(() => (store.tick = Date.now()), 1000);
}

export function nowMs(): number {
  return store.tick + store.skew;
}

export function segmentElapsed(seg: ActiveSegment, now = nowMs()): number {
  const running = seg.running_since ? Math.max(0, (now - new Date(seg.running_since).getTime()) / 1000) : 0;
  return seg.accumulated_seconds + running;
}

export function tagName(id: string): string {
  return store.tags.find((t) => t.id === id)?.name ?? "Unknown tag";
}

export function tagLabel(ids: string[]): string {
  return ids.length ? ids.map(tagName).join(" + ") : "Untagged";
}
