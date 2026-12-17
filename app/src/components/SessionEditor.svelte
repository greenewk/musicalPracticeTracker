<script lang="ts">
  // Edits a session as a Draft: used for end-of-session review, editing a
  // journal entry and adding a session after the fact.
  import type { Draft, DraftSegment } from "../lib/api";
  import { clock, localIso, minutes, parseDuration, timeOfDay, toInputValue } from "../lib/format";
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

  function setDuration(g: DraftSegment, input: HTMLInputElement) {
    const secs = parseDuration(input.value);
    if (secs === null) {
      input.value = clock(g.duration_seconds);
      return;
    }
    g.duration_seconds = secs;
    input.value = clock(secs);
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
        <button class:on={draft.instrument === "guitar"} onclick={() => (draft.instrument = "guitar")}><span class="dot guitar"></span>Guitar</button>
        <button class:on={draft.instrument === "piano"} onclick={() => (draft.instrument = "piano")}><span class="dot piano"></span>Piano</button>
      </div>
    {:else}
      <span class="inst {draft.instrument}">{draft.instrument === "guitar" ? "Guitar" : "Piano"}</span>
    {/if}
    {#if editableStart && draft.segments.length}
      <label class="row"><span class="faint small">Started</span>
        <input type="datetime-local" value={toInputValue(draft.segments[0].started_at)} onchange={(e) => setStart(e.currentTarget.value)} />
      </label>
    {/if}
    <span class="spacer"></span>
    <strong class="tnum">{minutes(total)}</strong>
  </div>

  <div class="parts">
    {#each draft.segments as g, i}
      <div class="segrow">
        <span class="time faint tnum">{timeOfDay(g.started_at)}</span>
        <div class="main">
          <TagPicker bind:selected={g.tag_ids} instrument={draft.instrument} placeholder={g.tag_ids.length ? "Add tag…" : "Untagged. Add a piece or technique…"} />
          <div class="row details">
            <label class="check"><input type="checkbox" bind:checked={g.metronome_used} /> Metronome</label>
            <label class="row bpmfield"><input class="bpm" type="number" min="20" max="400" placeholder="—" value={g.bpm ?? ""} onchange={(e) => (g.bpm = e.currentTarget.value ? Number(e.currentTarget.value) : null)} /><span class="faint small">BPM</span></label>
            <input class="notes" placeholder="Notes for this part" value={g.notes ?? ""} onchange={(e) => (g.notes = e.currentTarget.value || null)} />
          </div>
        </div>
        <div class="side">
          <input class="dur tnum" aria-label="Duration (minutes:seconds)" title="Minutes:seconds, or just minutes" value={clock(g.duration_seconds)} onchange={(e) => setDuration(g, e.currentTarget)} />
          <div class="row tools">
            <button class="ghost" title="Split into two parts" onclick={() => split(i)}>Split</button>
            {#if i < draft.segments.length - 1}<button class="ghost" title="Merge with the next part" onclick={() => mergeNext(i)}>Merge ↓</button>{/if}
            <button class="ghost danger" title="Remove this part" onclick={() => remove(i)}>Remove</button>
          </div>
        </div>
      </div>
    {/each}
  </div>

  <div class="row">
    <button class="ghost" onclick={addSegment}>+ Add part</button>
  </div>

  <textarea rows="2" placeholder="Session notes" value={draft.notes ?? ""} onchange={(e) => (draft.notes = e.currentTarget.value || null)}></textarea>
</div>

<style>
  .editor { display: flex; flex-direction: column; gap: 12px; }
  .seg .dot { margin-right: 6px; }
  .parts { border-top: 1px solid var(--line); }
  .segrow { display: grid; grid-template-columns: 76px 1fr auto; gap: 12px; padding: 12px 0; border-bottom: 1px solid var(--line); align-items: start; }
  .time { padding-top: 6px; }
  .main { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  .details { flex-wrap: wrap; gap: 14px; }
  .bpmfield { gap: 6px; }
  .bpm { width: 60px; text-align: center; }
  .notes { flex: 1; min-width: 180px; }
  .side { display: flex; flex-direction: column; align-items: flex-end; gap: 8px; }
  .dur { width: 84px; text-align: right; font-weight: 600; }
  .tools { gap: 0; }
  .tools button { height: 26px; padding: 0 8px; font-size: 12px; }
</style>
