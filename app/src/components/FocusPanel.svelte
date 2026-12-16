<script lang="ts">
  // The current focus on the idle Practice screen: plain facts per item, in
  // Greene's order. Clicking a row (or a rusty name) toggles it into the start
  // selection that the Start button uses.
  import { api, type FocusView, type Instrument, type Nudges } from "../lib/api";
  import { minutes, relative, weekStartIso } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import FocusEditor from "./FocusEditor.svelte";

  let { instrument, startTags = $bindable<string[]>([]) }: {
    instrument: Instrument;
    startTags: string[];
  } = $props();

  let view = $state<FocusView | null>(null);
  let nudges = $state<Nudges | null>(null);
  let loaded = $state(false);
  let loadError = $state(false);
  let editing = $state(false);
  // "Getting rusty": the name whose hide choices are showing, and whether the
  // hidden list is open.
  let hiding = $state<string | null>(null);
  let showHidden = $state(false);

  async function hide(tagId: string, days: number | null) {
    hiding = null;
    startTags = startTags.filter((x) => x !== tagId);
    await api.rustyHide(tagId, days).catch(() => {});
  }
  const unhide = (tagId: string) => api.rustyUnhide(tagId).catch(() => {});
  const untilLabel = (iso: string) => new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });

  // Reload on instrument change and on every data-changed event (store.timer
  // is replaced each time the backend reports a change).
  $effect(() => {
    void store.timer;
    const inst = instrument;
    Promise.all([api.focusView(inst, weekStartIso()), api.focusNudges(inst)])
      .then(([v, n]) => {
        if (inst !== instrument) return;
        view = v;
        nudges = n;
        loadError = false;
        loaded = true;
      })
      .catch(() => {
        if (inst !== instrument) return;
        loadError = true;
        loaded = true;
      });
  });

  function toggle(id: string) {
    startTags = startTags.includes(id) ? startTags.filter((x) => x !== id) : [...startTags, id];
  }

  const DAY = 86400000;
  const daysSince = (iso: string) => Math.max(0, Math.floor((Date.now() - new Date(iso).getTime()) / DAY));
  function idleFor(iso: string | null): string {
    if (!iso) return "idle";
    const days = daysSince(iso);
    if (days >= 365) return `idle ${Math.floor(days / 365)} yr`;
    return `idle ${Math.max(1, Math.floor(days / 30.4))} mo`;
  }
  const instName = (i: Instrument) => (i === "guitar" ? "Guitar" : "Piano");
  const hasNudges = $derived(!!nudges && (nudges.rusty.length > 0 || nudges.idle_instruments.length > 0 || nudges.hidden.length > 0));
</script>

{#if loaded}
  <section class="focus">
    {#if loadError && !view}
      <div class="head">
        <span class="muted">Couldn't load the focus.</span>
        <span class="spacer"></span>
        <button onclick={() => (editing = true)}>Set a focus</button>
      </div>
    {:else if view}
      <div class="head">
        <h2 class="name">Focus: {view.focus.name}</h2>
        <span class="spacer"></span>
        <span class="muted small tnum">This week: focus {minutes(view.week_focus_seconds)} · other {minutes(view.week_other_seconds)}</span>
        <button class="ghost edit" onclick={() => (editing = true)}>Edit focus</button>
      </div>
      {#if view.items.length}
        <div class="items" role="group" aria-label="Focus items">
          {#each view.items as it (it.tag_id)}
            {@const on = startTags.includes(it.tag_id)}
            <button class="item {instrument}" class:on aria-pressed={on} onclick={() => toggle(it.tag_id)}>
              <span class="mark" aria-hidden="true"></span>
              <span class="iname">{it.name}{#if it.kind !== "piece"}<span class="kind-badge">{it.kind}</span>{/if}</span>
              <span class="when muted">{it.last_played ? relative(it.last_played) : "not yet"}</span>
              <span class="time tnum">{minutes(it.seconds_in_focus)}</span>
              <span class="note faint" title={it.last_note ?? undefined}>{it.last_note ?? ""}</span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="faint small">No items yet. Add some with Edit focus.</p>
      {/if}
    {:else}
      <div class="head">
        <span class="muted">No focus for {instName(instrument).toLowerCase()} right now.</span>
        <span class="spacer"></span>
        <button onclick={() => (editing = true)}>Set a focus</button>
      </div>
    {/if}

    {#if hasNudges && nudges}
      <p class="rusty faint small">
        {#if nudges.rusty.length}<span>Getting rusty:</span>{/if}
        {#each nudges.rusty as r, i (r.tag_id)}
          {#if i > 0}<span class="sep">·</span>{/if}
          {#if hiding === r.tag_id}
            <span class="choose">
              <span>Hide {r.name}</span>
              <button class="link" onclick={() => hide(r.tag_id, 30)}>for 30 days</button>
              <span class="sep">·</span>
              <button class="link" onclick={() => hide(r.tag_id, null)}>for good</button>
              <span class="sep">·</span>
              <button class="link" onclick={() => (hiding = null)}>cancel</button>
            </span>
          {:else}
            <span class="ritem">
              <button class="link r {instrument}" class:on={startTags.includes(r.tag_id)} aria-pressed={startTags.includes(r.tag_id)} title="{r.sessions} sessions" onclick={() => toggle(r.tag_id)}>{r.name}<span class="tnum">({Math.floor(daysSince(r.last_played) / 7)} wk)</span></button>
              <button class="link x" title="Stop suggesting {r.name}" aria-label="Stop suggesting {r.name}" onclick={() => (hiding = r.tag_id)}>×</button>
            </span>
          {/if}
        {/each}
        {#each nudges.idle_instruments as [inst, last], i (inst)}
          {#if i > 0 || nudges.rusty.length}<span class="sep">·</span>{/if}
          <span>{instName(inst)}: {idleFor(last)}</span>
        {/each}
        {#if nudges.hidden.length}
          {#if nudges.rusty.length || nudges.idle_instruments.length}<span class="sep">·</span>{/if}
          <button class="link" aria-expanded={showHidden} onclick={() => (showHidden = !showHidden)}>{nudges.hidden.length} hidden</button>
        {/if}
      </p>
      {#if showHidden && nudges.hidden.length}
        <p class="rusty hidden-list faint small">
          <span>Not suggesting:</span>
          {#each nudges.hidden as h, i (h.tag_id)}
            {#if i > 0}<span class="sep">·</span>{/if}
            <span class="ritem">
              <span>{h.name}{#if h.until}<span class="tnum"> (until {untilLabel(h.until)})</span>{/if}</span>
              <button class="link" title="Suggest {h.name} again when it gets rusty" onclick={() => unhide(h.tag_id)}>show again</button>
            </span>
          {/each}
        </p>
      {/if}
    {/if}
  </section>
  <hr class="divider" />
{/if}

{#if editing}
  <FocusEditor {instrument} {view} onclose={() => (editing = false)} />
{/if}

<style>
  .focus { display: flex; flex-direction: column; gap: 8px; }
  .head { display: flex; align-items: center; gap: 12px; min-height: var(--control-h); }
  .name { font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .edit { margin-right: -10px; }

  .items { display: flex; flex-direction: column; margin: 0 -10px; }
  .item {
    display: grid; grid-template-columns: 14px minmax(140px, 1.3fr) 96px 92px minmax(0, 1.6fr); gap: 10px; align-items: center;
    height: 34px; padding: 0 10px; border: 0; border-radius: var(--radius-sm); background: transparent; text-align: left; justify-content: stretch;
  }
  .item:hover:not(:disabled) { background: rgba(255, 255, 255, 0.04); }
  .mark { width: 12px; height: 12px; border-radius: 4px; border: 1px solid var(--line-strong); }
  .iname { display: flex; align-items: center; gap: 8px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; }
  .when { font-size: 13px; white-space: nowrap; }
  .time { text-align: right; white-space: nowrap; font-size: 13px; color: var(--text); }
  .note { font-style: italic; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding-left: 8px; }

  /* Selected rows take the instrument's colour. */
  .item.guitar.on { background: var(--guitar-tint); }
  .item.piano.on { background: var(--piano-tint); }
  .item.guitar.on .mark { background: var(--guitar); border-color: var(--guitar); }
  .item.piano.on .mark { background: var(--piano); border-color: var(--piano); }
  .item.guitar.on .iname { color: var(--guitar); }
  .item.piano.on .iname { color: var(--piano); }

  .rusty { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; margin-top: 2px; }
  .rusty button.link { color: var(--muted); font-size: 12px; gap: 4px; }
  .rusty button.link:hover:not(:disabled) { color: var(--text); text-decoration: underline; text-underline-offset: 2px; }
  .rusty button.r.guitar.on { color: var(--guitar); }
  .rusty button.r.piano.on { color: var(--piano); }
  .sep { color: var(--line-strong); }
  .ritem { display: inline-flex; align-items: baseline; gap: 2px; }
  .choose { display: inline-flex; align-items: baseline; gap: 4px; }
  .choose > span:first-child { color: var(--text); }
  .rusty button.x { opacity: 0; padding: 0 2px; color: var(--faint); }
  .ritem:hover button.x, .rusty button.x:focus-visible { opacity: 1; }
  .rusty button.x:hover:not(:disabled) { color: var(--text); text-decoration: none; }
  .hidden-list { margin-top: -4px; }
  .hidden-list .ritem { gap: 6px; }
  .hidden-list button.link { color: var(--faint); text-decoration: underline; text-underline-offset: 2px; }
</style>
