<script lang="ts">
  import { api, errorText, type Draft, type Instrument, type SessionView } from "../lib/api";
  import { dayLabel, localIso, minutes, timeOfDay } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import SessionEditor from "../components/SessionEditor.svelte";
  import ClipList from "../components/ClipList.svelte";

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
  <div class="page-head">
    <h1>Journal</h1>
    <span class="spacer"></span>
    <button onclick={newSession}>+ Add session</button>
  </div>

  <div class="row filters">
    <div class="seg">
      <button class:on={instrument === null} onclick={() => (instrument = null)}>All</button>
      <button class:on={instrument === "guitar"} onclick={() => (instrument = "guitar")}><span class="dot guitar"></span>Guitar</button>
      <button class:on={instrument === "piano"} onclick={() => (instrument = "piano")}><span class="dot piano"></span>Piano</button>
    </div>
    <input class="search" placeholder="Search tags and notes" bind:value={search} />
    {#if tagFilterName}<span class="chip">{tagFilterName}<button aria-label="Clear tag filter" onclick={() => (tagId = null)}>×</button></span>{/if}
  </div>

  {#if editing}
    <div class="panel edit">
      <h2>{editing.id ? "Edit session" : "Add a session"}</h2>
      <SessionEditor bind:draft={editing.draft} editableStart editableInstrument={!editing.id} />
      <div class="row"><button class="primary" onclick={saveEdit}>Save</button><button class="ghost" onclick={() => (editing = null)}>Cancel</button></div>
    </div>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}

  {#each groups as g}
    <section class="day">
      <div class="dayhead">
        <h3>{dayLabel(g.items[0].started_at)}</h3>
        <span class="faint small tnum">{minutes(g.items.reduce((n, s) => n + s.duration_seconds, 0))}</span>
      </div>
      {#each g.items as s (s.id)}
        <article class="session {s.instrument}">
          <div class="when">
            <span class="tnum">{timeOfDay(s.started_at)}</span>
            {#if instrument === null}<span class="inst {s.instrument}">{s.instrument === "guitar" ? "Guitar" : "Piano"}</span>{/if}
          </div>
          <div class="body">
            {#each s.segments as seg}
              <div class="part">
                <div class="tags">
                  {#each seg.tags as t}
                    <button class="chip {t.kind}" title="Show only {t.name}" onclick={() => (tagId = t.id)}>{t.name}</button>
                  {:else}
                    <span class="chip untagged">Untagged</span>
                  {/each}
                  {#if seg.metronome_used || seg.bpm}<span class="faint small">{seg.metronome_used ? "♩" : ""}{seg.bpm ? ` ${seg.bpm} BPM` : seg.metronome_used ? " metronome" : ""}</span>{/if}
                  {#if seg.notes}<span class="faint small note" title={seg.notes}>{seg.notes}</span>{/if}
                </div>
                {#if s.segments.length > 1}<span class="faint small tnum">{minutes(seg.duration_seconds)}</span>{/if}
              </div>
            {/each}
            {#if s.segments.length > 1}
              <div class="split" aria-hidden="true">
                {#each s.segments as seg}<span style="flex: {seg.duration_seconds}"></span>{/each}
              </div>
            {/if}
            {#if s.notes}<p class="notes">{s.notes}</p>{/if}
            {#if s.clips?.length}<ClipList clips={s.clips} showTags={s.segments.length > 1} />{/if}
          </div>
          <div class="side">
            <strong class="tnum">{minutes(s.duration_seconds)}</strong>
            <div class="actions" class:show={confirmDelete === s.id}>
              {#if confirmDelete === s.id}
                <button class="danger" onclick={() => del(s.id)}>Delete</button><button class="ghost" onclick={() => (confirmDelete = null)}>Keep</button>
              {:else}
                <button class="ghost" onclick={() => (editing = { id: s.id, draft: toDraft(s) })}>Edit</button>
                <button class="ghost" onclick={() => (confirmDelete = s.id)}>Delete…</button>
              {/if}
            </div>
          </div>
        </article>
      {/each}
    </section>
  {:else}
    <p class="muted">No sessions yet. Start the timer, add one by hand, or import your Andante history.</p>
  {/each}

  {#if more && sessions.length}<div><button onclick={() => load(false)}>Load more</button></div>{/if}
</div>

<style>
  .filters { flex-wrap: wrap; }
  .seg .dot { margin-right: 6px; }
  .search { width: 260px; }
  .edit { display: flex; flex-direction: column; gap: 14px; }
  .day { display: flex; flex-direction: column; }
  .dayhead { display: flex; align-items: baseline; justify-content: space-between; padding: 22px 0 6px; }
  .session { display: grid; grid-template-columns: 92px 1fr auto; gap: 14px; padding: 11px 0; border-top: 1px solid var(--line); position: relative; }
  .when { display: flex; flex-direction: column; gap: 4px; color: var(--muted); padding-top: 2px; }
  .body { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .part { display: flex; gap: 10px; align-items: center; }
  .tags { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; flex: 1; min-width: 0; }
  .note { max-width: 360px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .notes { color: var(--muted); font-size: 13px; }
  .split { display: flex; gap: 2px; height: 4px; margin-top: 2px; border-radius: 2px; overflow: hidden; }
  .split span { background: var(--neutral-bar); opacity: 0.55; }
  .split span:nth-child(even) { opacity: 0.3; }
  .session.guitar .split span { background: var(--guitar); }
  .session.piano .split span { background: var(--piano); }
  .side { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; padding-top: 2px; }
  .actions { display: flex; gap: 2px; opacity: 0; transition: opacity 0.12s; }
  .actions button { height: 24px; padding: 0 8px; font-size: 12px; }
  .session:hover .actions, .session:focus-within .actions, .actions.show { opacity: 1; }
</style>
