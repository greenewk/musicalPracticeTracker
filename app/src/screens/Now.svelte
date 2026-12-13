<script lang="ts">
  import { api, errorText, type Instrument } from "../lib/api";
  import { clock, minutes, timeOfDay } from "../lib/format";
  import { segmentElapsed, store, tagLabel } from "../lib/store.svelte";
  import TagPicker from "../components/TagPicker.svelte";

  let { onReview }: { onReview: () => void } = $props();

  let error = $state("");
  let startTags = $state<string[]>([]);
  let instrument = $state<Instrument>((localStorage.getItem("instrument") as Instrument) ?? "guitar");
  let hotkey = $state("");
  api.hotkeyGet().then((h) => (hotkey = h));

  const t = $derived(store.timer);
  const active = $derived(t?.active ?? null);
  const current = $derived(active ? active.segments[active.segments.length - 1] : null);
  const now = $derived(store.tick + store.skew);
  const paused = $derived(!!current && !current.running_since);

  let switchTags = $state<string[]>([]);
  let bpm = $state<string>("");
  let notes = $state("");
  let metronome = $state(false);
  let lastSegKey = "";
  $effect(() => {
    // Load the running segment's details when it changes.
    const key = active ? `${active.started_at}-${active.segments.length}` : "";
    if (key !== lastSegKey) {
      lastSegKey = key;
      bpm = current?.bpm?.toString() ?? "";
      notes = current?.notes ?? "";
      metronome = current?.metronome_used ?? false;
      switchTags = [];
    }
  });

  async function run(f: () => Promise<unknown>) {
    try {
      error = "";
      await f();
    } catch (e) {
      error = errorText(e);
    }
  }

  const start = () => run(async () => {
    localStorage.setItem("instrument", instrument);
    await api.timerStart(instrument, startTags);
    startTags = [];
  });
  const saveDetails = () => run(() => api.timerDetails(metronome, bpm ? Number(bpm) : null, notes || null));
  const doSwitch = () => run(async () => { await saveDetails(); await api.timerSwitch(switchTags); });
  const stop = () => run(async () => { await saveDetails(); await api.timerStop(); onReview(); });

  let confirmCancel = $state(false);
  function fmtHotkey(h: string) {
    return h.replace("Control", "⌃").replace("Alt", "⌥").replace("Shift", "⇧").replace(/Super|Command|Cmd|Meta/, "⌘").replace(/Key([A-Z])/, "$1").replace("Space", "Space").replaceAll("+", "");
  }
</script>

<div class="page">
  {#if t?.gap && active}
    <div class="banner row">
      <span>The timer kept running while your Mac was away from {timeOfDay(t.gap.from)} to {timeOfDay(t.gap.to)} ({minutes((new Date(t.gap.to).getTime() - new Date(t.gap.from).getTime()) / 1000)}).</span>
      <span class="spacer"></span>
      <button onclick={() => run(() => api.timerResolveGap(true))}>Keep that time</button>
      <button class="primary" onclick={() => run(() => api.timerResolveGap(false))}>Don't count it</button>
    </div>
  {/if}

  {#if t?.draft}
    <div class="banner row"><span>A finished session is waiting for review.</span><span class="spacer"></span><button class="primary" onclick={onReview}>Review it</button></div>
  {/if}

  {#if active && current}
    <section class="card running">
      <div class="row">
        <span class="chip">{active.instrument === "guitar" ? "Guitar" : "Piano"}</span>
        <span class="muted">Session {clock(active.segments.reduce((s, g) => s + segmentElapsed(g, now), 0))}</span>
      </div>
      <div class="big">{clock(segmentElapsed(current, now))}</div>
      <div class="what">{tagLabel(current.tag_ids)}{#if paused} <span class="muted">(paused)</span>{/if}</div>

      <div class="row details">
        <label class="row"><input type="checkbox" bind:checked={metronome} onchange={saveDetails} /> Metronome</label>
        <label class="row">BPM <input class="bpm" type="number" min="20" max="400" bind:value={bpm} onchange={saveDetails} /></label>
        <input class="notes" placeholder="Note for this part (e.g. what to work on next)" bind:value={notes} onchange={saveDetails} />
      </div>

      <div class="row controls">
        <button onclick={() => run(paused ? api.timerResume : api.timerPause)}>{paused ? "Resume" : "Pause"}</button>
        <button class="primary" onclick={stop}>Stop and review</button>
        <span class="spacer"></span>
        {#if confirmCancel}
          <span class="muted">Discard this session?</span>
          <button class="danger" onclick={() => run(async () => { await api.timerCancel(); confirmCancel = false; })}>Discard</button>
          <button class="ghost" onclick={() => (confirmCancel = false)}>Keep</button>
        {:else}
          <button class="ghost" onclick={() => (confirmCancel = true)}>Discard…</button>
        {/if}
      </div>
    </section>

    <section class="card">
      <h3>Switch to</h3>
      <div class="row sw">
        <TagPicker bind:selected={switchTags} instrument={active.instrument} placeholder="Next piece or technique" />
        <span class="spacer"></span>
        <button onclick={doSwitch}>Switch</button>
        <button class="ghost" title="Change what the current part is tagged with" onclick={() => run(() => api.timerRetag(switchTags))}>Retag current</button>
      </div>
      <p class="muted small">Tip: press <span class="kbd">{fmtHotkey(hotkey)}</span> from any app to switch without opening this window.</p>
    </section>

    {#if active.segments.length > 1}
      <section class="card">
        <h3>This session</h3>
        <table>
          <tbody>
            {#each active.segments as g, i}
              <tr><td class="muted">{timeOfDay(g.started_at)}</td><td>{tagLabel(g.tag_ids)}{#if i === active.segments.length - 1} <span class="muted">· now</span>{/if}</td><td class="num">{clock(segmentElapsed(g, now))}</td></tr>
            {/each}
          </tbody>
        </table>
      </section>
    {/if}
  {:else if !t?.draft}
    <section class="card start">
      <h1>Start practicing</h1>
      <div class="row">
        <div class="seg">
          <button class:on={instrument === "guitar"} onclick={() => (instrument = "guitar")}>Guitar</button>
          <button class:on={instrument === "piano"} onclick={() => (instrument = "piano")}>Piano</button>
        </div>
      </div>
      <TagPicker bind:selected={startTags} {instrument} placeholder="Piece or technique (optional)" />
      <div class="row"><button class="primary" onclick={start}>Start timer</button></div>
      <p class="muted">Or press <span class="kbd">{fmtHotkey(hotkey)}</span> from any app, or use the menu-bar icon.</p>
    </section>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 14px; max-width: 820px; }
  .running { display: flex; flex-direction: column; gap: 12px; }
  .big { font-size: 64px; font-weight: 300; font-variant-numeric: tabular-nums; letter-spacing: -1px; }
  .what { font-size: 20px; font-weight: 600; }
  .details { flex-wrap: wrap; }
  .bpm { width: 76px; }
  .notes { flex: 1; min-width: 220px; }
  .sw { margin-top: 8px; }
  .small { font-size: 12px; margin: 10px 0 0; }
  .start { display: flex; flex-direction: column; gap: 14px; }
</style>
