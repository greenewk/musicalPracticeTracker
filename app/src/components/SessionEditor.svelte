<script lang="ts">
  // Edits a session as a Draft: used for end-of-session review, editing a
  // journal entry and adding a session after the fact.
  import type { Draft, DraftSegment } from "../lib/api";
  import { localIso, minutes, timeOfDay, toInputValue } from "../lib/format";
  import TagPicker from "./TagPicker.svelte";

  let { draft = $bindable<Draft>(), editableStart = false, editableInstrument = false }: {
    draft: Draft;
    editableStart?: boolean;
    editableInstrument?: boolean;
  } = $props();

  const total = $derived(draft.segments.reduce((s, g) => s + g.duration_seconds, 0));

  /** After durations change, lay segments end to end from the first start. */
  function relayout() {
    let t = new Date(draft.segments[0]?.started_at ?? new Date()).getTime();
    for (const g of draft.segments) {
      g.started_at = localIso(new Date(t));
      t += g.duration_seconds * 1000;
      g.ended_at = localIso(new Date(t));
    }
  }

  function setMinutes(g: DraftSegment, v: string) {
    const m = Math.max(0, Number(v) || 0);
    g.duration_seconds = Math.round(m * 60);
    relayout();
  }

  function split(i: number) {
    const g = draft.segments[i];
    const half = Math.round(g.duration_seconds / 2);
    const second: DraftSegment = { ...g, tag_ids: [], duration_seconds: g.duration_seconds - half, notes: null, bpm: null, metronome_used: false };
    g.duration_seconds = half;
    draft.segments.splice(i + 1, 0, second);
    relayout();
  }

  function mergeNext(i: number) {
    const a = draft.segments[i];
    const b = draft.segments[i + 1];
    a.duration_seconds += b.duration_seconds;
    a.tag_ids = [...new Set([...a.tag_ids, ...b.tag_ids])];
    a.notes = [a.notes, b.notes].filter(Boolean).join(" · ") || null;
    a.metronome_used = a.metronome_used || b.metronome_used;
    a.bpm = a.bpm ?? b.bpm;
    draft.segments.splice(i + 1, 1);
    relayout();
  }

  function remove(i: number) {
    draft.segments.splice(i, 1);
    if (draft.segments.length) relayout();
  }

  function addSegment() {
    const last = draft.segments[draft.segments.length - 1];
    const start = last ? last.ended_at : localIso(new Date());
    draft.segments.push({ tag_ids: [], started_at: start, ended_at: start, duration_seconds: 10 * 60, metronome_used: false, bpm: null, notes: null });
    relayout();
  }

  function setStart(v: string) {
    if (!v || !draft.segments.length) return;
    draft.segments[0].started_at = localIso(new Date(v));
    relayout();
  }
</script>

<div class="editor">
  <div class="row head">
    {#if editableInstrument}
      <div class="seg">
        <button class:on={draft.instrument === "guitar"} onclick={() => (draft.instrument = "guitar")}>Guitar</button>
        <button class:on={draft.instrument === "piano"} onclick={() => (draft.instrument = "piano")}>Piano</button>
      </div>
    {:else}
      <span class="chip">{draft.instrument === "guitar" ? "Guitar" : "Piano"}</span>
    {/if}
    {#if editableStart && draft.segments.length}
      <label class="row muted">Started
        <input type="datetime-local" value={toInputValue(draft.segments[0].started_at)} onchange={(e) => setStart(e.currentTarget.value)} />
      </label>
    {/if}
    <span class="spacer"></span>
    <strong>{minutes(total)}</strong>
  </div>

  {#each draft.segments as g, i}
    <div class="segrow card">
      <div class="row top">
        <span class="time muted">{timeOfDay(g.started_at)}</span>
        <div class="tags"><TagPicker bind:selected={g.tag_ids} instrument={draft.instrument} /></div>
        <label class="row mins"><input type="number" min="0" step="any" value={g.duration_seconds < 600 ? Math.round(g.duration_seconds / 6) / 10 : Math.round(g.duration_seconds / 60)} onchange={(e) => setMinutes(g, e.currentTarget.value)} /> min</label>
      </div>
      <div class="row details">
        <label class="row"><input type="checkbox" bind:checked={g.metronome_used} /> Metronome</label>
        <label class="row">BPM <input class="bpm" type="number" min="20" max="400" value={g.bpm ?? ""} onchange={(e) => (g.bpm = e.currentTarget.value ? Number(e.currentTarget.value) : null)} /></label>
        <input class="notes" placeholder="Notes for this part" value={g.notes ?? ""} onchange={(e) => (g.notes = e.currentTarget.value || null)} />
        <span class="spacer"></span>
        <button class="ghost" title="Split into two parts" onclick={() => split(i)}>Split</button>
        {#if i < draft.segments.length - 1}<button class="ghost" title="Merge with the next part" onclick={() => mergeNext(i)}>Merge ↓</button>{/if}
        <button class="ghost danger" title="Remove this part" onclick={() => remove(i)}>Remove</button>
      </div>
    </div>
  {/each}

  <div class="row">
    <button class="ghost" onclick={addSegment}>+ Add part</button>
  </div>

  <textarea rows="2" placeholder="Session notes" value={draft.notes ?? ""} onchange={(e) => (draft.notes = e.currentTarget.value || null)}></textarea>
</div>

<style>
  .editor { display: flex; flex-direction: column; gap: 10px; }
  .segrow { display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; }
  .top { align-items: flex-start; }
  .time { width: 70px; padding-top: 4px; }
  .tags { flex: 1; }
  .mins input { width: 72px; }
  .details { padding-left: 78px; flex-wrap: wrap; }
  .bpm { width: 70px; }
  .notes { flex: 1; min-width: 180px; }
</style>
