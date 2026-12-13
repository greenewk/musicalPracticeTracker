<script lang="ts">
  import { api, errorText, type Draft, type Instrument, type SessionView } from "../lib/api";
  import { dayLabel, localIso, minutes, timeOfDay } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import SessionEditor from "../components/SessionEditor.svelte";

  let instrument = $state<Instrument | null>(null);
  let search = $state("");
  let tagId = $state<string | null>(null);
  let sessions = $state<SessionView[]>([]);
  let more = $state(true);
  let error = $state("");
  const PAGE = 60;

  let editing = $state<{ id: string | null; draft: Draft } | null>(null);
  let confirmDelete = $state<string | null>(null);

  async function load(reset = true) {
    try {
      const page = await api.journal({ instrument, search, tagId, limit: PAGE, offset: reset ? 0 : sessions.length });
      sessions = reset ? page : [...sessions, ...page];
      more = page.length === PAGE;
    } catch (e) {
      error = errorText(e);
    }
  }

  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    void instrument; void search; void tagId; void store.tags;
    clearTimeout(timer);
    timer = setTimeout(() => load(true), 200);
  });

  const groups = $derived.by(() => {
    const out: { day: string; items: SessionView[] }[] = [];
    for (const s of sessions) {
      const day = new Date(s.started_at).toDateString();
      const g = out[out.length - 1];
      if (g && g.day === day) g.items.push(s);
      else out.push({ day, items: [s] });
    }
    return out;
  });

  function toDraft(s: SessionView): Draft {
    return {
      instrument: s.instrument,
      notes: s.notes,
      segments: s.segments.map((g) => ({
        tag_ids: g.tags.map((t) => t.id),
        started_at: g.started_at,
        ended_at: g.ended_at,
        duration_seconds: g.duration_seconds,
        metronome_used: g.metronome_used,
        bpm: g.bpm,
        notes: g.notes,
      })),
    };
  }

  function newSession() {
    const start = new Date(Date.now() - 30 * 60000);
    const end = new Date();
    editing = {
      id: null,
      draft: {
        instrument: instrument ?? ((localStorage.getItem("instrument") as Instrument) || "guitar"),
        notes: null,
        segments: [{ tag_ids: [], started_at: localIso(start), ended_at: localIso(end), duration_seconds: 1800, metronome_used: false, bpm: null, notes: null }],
      },
    };
  }

  async function saveEdit() {
    if (!editing) return;
    try {
      const d = $state.snapshot(editing.draft);
      if (editing.id) await api.sessionReplace(editing.id, d);
      else await api.sessionAdd(d);
      editing = null;
      load(true);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function del(id: string) {
    await api.sessionDelete(id);
    confirmDelete = null;
    load(true);
  }

  const tagFilterName = $derived(tagId ? store.tags.find((t) => t.id === tagId)?.name : null);
</script>

<div class="page">
  <div class="row">
    <h1>Journal</h1>
    <span class="spacer"></span>
    <button onclick={newSession}>+ Add session</button>
  </div>

  <div class="row filters">
    <div class="seg">
      <button class:on={instrument === null} onclick={() => (instrument = null)}>All</button>
      <button class:on={instrument === "guitar"} onclick={() => (instrument = "guitar")}>Guitar</button>
      <button class:on={instrument === "piano"} onclick={() => (instrument = "piano")}>Piano</button>
    </div>
    <input class="search" placeholder="Search tags and notes" bind:value={search} />
    {#if tagFilterName}<span class="chip">{tagFilterName}<button onclick={() => (tagId = null)}>×</button></span>{/if}
  </div>

  {#if editing}
    <div class="card edit">
      <h2>{editing.id ? "Edit session" : "Add a session"}</h2>
      <SessionEditor bind:draft={editing.draft} editableStart editableInstrument={!editing.id} />
      <div class="row"><button class="primary" onclick={saveEdit}>Save</button><button class="ghost" onclick={() => (editing = null)}>Cancel</button></div>
    </div>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}

  {#each groups as g}
    <h3 class="day">{dayLabel(g.items[0].started_at)}</h3>
    {#each g.items as s (s.id)}
      <div class="card session">
        <div class="row">
          <span class="muted">{timeOfDay(s.started_at)}</span>
          {#if instrument === null}<span class="chip">{s.instrument === "guitar" ? "Guitar" : "Piano"}</span>{/if}
          <span class="spacer"></span>
          <strong>{minutes(s.duration_seconds)}</strong>
          <button class="ghost" onclick={() => (editing = { id: s.id, draft: toDraft(s) })}>Edit</button>
          {#if confirmDelete === s.id}
            <button class="danger" onclick={() => del(s.id)}>Delete</button><button class="ghost" onclick={() => (confirmDelete = null)}>Keep</button>
          {:else}
            <button class="ghost" onclick={() => (confirmDelete = s.id)}>Delete…</button>
          {/if}
        </div>
        {#each s.segments as seg}
          <div class="row part">
            <div class="tags row">
              {#each seg.tags as t}
                <button class="chip {t.kind}" onclick={() => (tagId = t.id)}>{t.name}</button>
              {:else}
                <span class="chip untagged">Untagged</span>
              {/each}
            </div>
            {#if seg.bpm || seg.metronome_used}<span class="muted small">{seg.metronome_used ? "♩ metronome" : ""}{seg.bpm ? ` ${seg.bpm} BPM` : ""}</span>{/if}
            {#if seg.notes}<span class="muted small note">{seg.notes}</span>{/if}
            <span class="spacer"></span>
            {#if s.segments.length > 1}<span class="muted num">{minutes(seg.duration_seconds)}</span>{/if}
          </div>
        {/each}
        {#if s.notes}<p class="notes">{s.notes}</p>{/if}
      </div>
    {/each}
  {:else}
    <p class="muted">No sessions yet. Start the timer, add one by hand, or import your Andante history.</p>
  {/each}

  {#if more && sessions.length}<button onclick={() => load(false)}>Load more</button>{/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 10px; max-width: 900px; }
  .filters { flex-wrap: wrap; }
  .search { width: 260px; }
  .day { margin-top: 14px; }
  .session { display: flex; flex-direction: column; gap: 6px; padding: 10px 14px; }
  .part { padding-left: 2px; }
  .tags { flex-wrap: wrap; gap: 6px; }
  .tags .chip { cursor: pointer; }
  .small { font-size: 12px; }
  .note { max-width: 380px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .notes { margin: 2px 0 0; color: var(--muted); }
  .edit { display: flex; flex-direction: column; gap: 12px; }
</style>
