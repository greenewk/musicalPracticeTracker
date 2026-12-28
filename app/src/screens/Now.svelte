<script lang="ts">
  import { api, errorText, type Instrument, type ListenSettings, type ListenStatus, type Summary } from "../lib/api";
  import { clock, localIso, minutes, timeOfDay, weekStartIso } from "../lib/format";
  import { segmentElapsed, store, tagLabel } from "../lib/store.svelte";
  import TagPicker from "../components/TagPicker.svelte";
  import RecentTags from "../components/RecentTags.svelte";
  import FocusPanel from "../components/FocusPanel.svelte";
  import AddSession from "../components/AddSession.svelte";

  let { onReview }: { onReview: () => void } = $props();

  let error = $state("");
  let startTags = $state<string[]>([]);
  let instrument = $state<Instrument>((localStorage.getItem("instrument") as Instrument) ?? "guitar");
  let hotkey = $state("");
  api.hotkeyGet().then((h) => (hotkey = h));
  let clipHotkey = $state("");
  api.clipHotkeyGet().then((h) => (clipHotkey = h)).catch(() => {});

  const t = $derived(store.timer);
  const active = $derived(t?.active ?? null);
  const current = $derived(active ? active.segments[active.segments.length - 1] : null);
  const now = $derived(store.tick + store.skew);
  const paused = $derived(!!current && !current.running_since);
  const autoPaused = $derived(paused && !!active?.auto_paused);

  // Idle pause and clips: settings, and whether the mic (clips only) is working.
  const idleMinutes = $derived(
    autoPaused && active?.idle_since ? Math.max(1, Math.round((now - new Date(active.idle_since).getTime()) / 60000)) : 0,
  );
  let listen = $state<ListenSettings | null>(null);
  let mic = $state<ListenStatus | null>(null);
  api.listenSettingsGet().then((l) => (listen = l)).catch(() => {});
  $effect(() => {
    if (!active) return;
    const poll = () => api.listenStatus().then((m) => (mic = m)).catch(() => {});
    poll();
    const id = setInterval(poll, 1000);
    return () => clearInterval(id);
  });

  // Today and this week, refreshed whenever the timer state changes.
  let today = $state<Summary | null>(null);
  let week = $state<Summary | null>(null);
  $effect(() => {
    void store.timer;
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    api.statsSummary(localIso(d), null, null).then((s) => (today = s)).catch(() => {});
    api.statsSummary(weekStartIso(d), null, null).then((s) => (week = s)).catch(() => {});
  });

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

  // Adding a session by hand (forgot to start the timer).
  let adding = $state(false);
  let added = $state("");
  function closeAdd(seconds: number | null) {
    adding = false;
    if (seconds !== null) {
      startTags = [];
      added = `Added a ${minutes(seconds)} session. Edit it any time in the Journal.`;
      setTimeout(() => (added = ""), 6000);
    }
  }

  let confirmCancel = $state(false);
  function fmtHotkey(h: string) {
    return h.replace("Control", "⌃").replace("Alt", "⌥").replace("Shift", "⇧").replace(/Super|Command|Cmd|Meta/, "⌘").replace(/Key([A-Z])/, "$1").replaceAll("+", "");
  }
  const sessionTotal = $derived(active ? active.segments.reduce((s, g) => s + segmentElapsed(g, now), 0) : 0);
</script>

<div class="page">
  <div class="page-head">
    <h1>{active ? "Practicing" : "Practice"}</h1>
    <span class="spacer"></span>
    {#if today && week}
      <span class="muted small tnum">Today <strong>{minutes(today.seconds + (active ? sessionTotal : 0))}</strong> · This week <strong>{minutes(week.seconds + (active ? sessionTotal : 0))}</strong></span>
    {/if}
  </div>

  {#if t?.gap && active}
    <div class="banner warn">
      <span>The timer kept running while your Mac was away from {timeOfDay(t.gap.from)} to {timeOfDay(t.gap.to)} ({minutes((new Date(t.gap.to).getTime() - new Date(t.gap.from).getTime()) / 1000)}).</span>
      <span class="spacer"></span>
      <button onclick={() => run(() => api.timerResolveGap(true))}>Keep that time</button>
      <button class="primary" onclick={() => run(() => api.timerResolveGap(false))}>Don't count it</button>
    </div>
  {/if}

  {#if t?.draft}
    <div class="banner"><span>A finished session is waiting for review.</span><span class="spacer"></span><button class="primary" onclick={onReview}>Review it</button></div>
  {/if}

  {#if active && current && autoPaused}
    <div class="banner idle" role="alert">
      <div class="idle-text">
        <strong>Paused: no keyboard or mouse input for {listen?.idle_minutes ?? 15} minutes.</strong>
        <span>The idle time{active.idle_since ? ` since ${timeOfDay(active.idle_since)}` : ""} isn't counted. If you were playing the whole time, keep it.</span>
      </div>
      <span class="spacer"></span>
      <button class="primary" onclick={() => run(api.timerKeepIdle)}>I was still playing (keep {idleMinutes} min)</button>
      <button onclick={() => run(api.timerResume)}>Resume</button>
    </div>
  {/if}

  {#if active && current}
    <section class="panel running" class:idle={autoPaused}>
      <div class="row">
        <span class="inst {active.instrument}">{active.instrument === "guitar" ? "Guitar" : "Piano"}</span>
        <span class="faint small tnum">Session {clock(sessionTotal)}</span>
      </div>
      <div class="what">{tagLabel(current.tag_ids)}{#if autoPaused} <span class="faint">· paused, idle</span>{:else if paused} <span class="faint">· paused</span>{/if}</div>
      <div class="big" class:paused>{clock(segmentElapsed(current, now))}</div>

      <div class="row details">
        <label class="check"><input type="checkbox" bind:checked={metronome} onchange={saveDetails} /> Metronome</label>
        <label class="row bpmfield"><input class="bpm" type="number" min="20" max="400" placeholder="—" bind:value={bpm} onchange={saveDetails} /><span class="faint small">BPM</span></label>
        <input class="notes" placeholder="Note for this part, e.g. what to work on next" bind:value={notes} onchange={saveDetails} />
      </div>

      <div class="row controls">
        <button class="primary" onclick={stop}>Stop and review</button>
        <button onclick={() => run(paused ? api.timerResume : api.timerPause)}>{paused ? "Resume" : "Pause"}</button>
        {#if listen?.replay_enabled}
          <button title="Or press {fmtHotkey(clipHotkey)} in any app" onclick={() => run(api.clipSave)}>Save last {listen.replay_minutes} min</button>
        {/if}
        <span class="spacer"></span>
        {#if confirmCancel}
          <span class="muted small">Discard this session?</span>
          <button class="danger" onclick={() => run(async () => { await api.timerCancel(); confirmCancel = false; })}>Discard</button>
          <button class="ghost" onclick={() => (confirmCancel = false)}>Keep</button>
        {:else}
          <button class="ghost" onclick={() => (confirmCancel = true)}>Discard…</button>
        {/if}
      </div>
      {#if store.clipNotice}
        <p class="small" class:error={!store.clipNotice.ok} class:muted={store.clipNotice.ok}>{store.clipNotice.text}</p>
      {/if}
      {#if (listen?.enabled || listen?.replay_enabled) && !paused}
        <div class="mic faint small">
          {#if mic?.error}
            <span class="error">{mic.error}</span>
          {:else}
            <span class="dot" class:on={mic?.listening}></span>{[
              listen.enabled ? `Pauses after ${listen.idle_minutes} min with no keyboard or mouse input` : "",
              listen.replay_enabled ? (mic?.listening ? `keeping the last ${listen.replay_minutes} min (${fmtHotkey(clipHotkey)} saves it)` : "starting the microphone for clips…") : "",
            ].filter(Boolean).join(" · ").replace(/^./, (c) => c.toUpperCase())}
          {/if}
        </div>
      {/if}

      <hr class="divider" />

      <div class="switch">
        <h3>Switch to</h3>
        <div class="row sw">
          <TagPicker bind:selected={switchTags} instrument={active.instrument} placeholder="Next piece or technique" />
          <span class="spacer"></span>
          <button disabled={!switchTags.length} onclick={doSwitch}>Switch</button>
          <button class="ghost" disabled={!switchTags.length} title="Change what the current part is tagged with" onclick={() => run(() => api.timerRetag(switchTags))}>Retag current</button>
        </div>
        <RecentTags instrument={active.instrument} bind:selected={switchTags} exclude={current.tag_ids} limit={6} />
        <p class="faint small">Press <span class="kbd">{fmtHotkey(hotkey)}</span> in any app to switch without opening this window.</p>
      </div>
    </section>

    {#if active.segments.length > 1}
      <section class="parts">
        <h3>This session</h3>
        <table>
          <tbody>
            {#each active.segments as g, i}
              <tr class:now={i === active.segments.length - 1}>
                <td class="faint tnum when">{timeOfDay(g.started_at)}</td>
                <td>{tagLabel(g.tag_ids)}</td>
                <td class="num">{clock(segmentElapsed(g, now))}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    {/if}
  {:else if adding}
    <AddSession {instrument} tagIds={startTags} onclose={closeAdd} />
  {:else if !t?.draft}
    {#if added}<div class="banner"><span>{added}</span></div>{/if}
    <section class="panel start">
      <div class="row">
        <h2>What are you working on?</h2>
        <span class="spacer"></span>
        <div class="seg">
          <button class:on={instrument === "guitar"} onclick={() => { instrument = "guitar"; startTags = []; }}><span class="dot guitar"></span>Guitar</button>
          <button class:on={instrument === "piano"} onclick={() => { instrument = "piano"; startTags = []; }}><span class="dot piano"></span>Piano</button>
        </div>
      </div>
      <FocusPanel {instrument} bind:startTags />
      <TagPicker bind:selected={startTags} {instrument} wide placeholder="Search pieces and techniques (optional)" />
      <RecentTags {instrument} bind:selected={startTags} />
      <div class="row go">
        <button class="primary big-btn" onclick={start}>Start timer</button>
        <span class="faint small">or press <span class="kbd">{fmtHotkey(hotkey)}</span> in any app, or use the menu-bar icon</span>
        <span class="spacer"></span>
        <button class="ghost" title="Log practice you did without the timer" onclick={() => { added = ""; adding = true; }}>Forgot the timer? Add a session</button>
      </div>
    </section>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .page { max-width: 760px; }
  .running { display: flex; flex-direction: column; gap: 14px; }
  .what { font-size: 22px; font-weight: 650; letter-spacing: -0.01em; margin-top: 4px; }
  .big { font-size: 76px; font-weight: 250; font-variant-numeric: tabular-nums; letter-spacing: -0.03em; line-height: 1; margin: -4px 0 4px; }
  .big.paused { color: var(--faint); }
  .banner.idle { background: color-mix(in srgb, var(--warn) 16%, var(--surface)); border: 1px solid var(--warn); padding: 14px 16px; gap: 10px; flex-wrap: wrap; }
  .idle-text { display: flex; flex-direction: column; gap: 2px; }
  .idle-text strong { color: var(--warn); font-size: 15px; }
  .idle-text span { color: var(--muted); font-size: 13px; }
  .panel.running.idle .big { color: var(--warn); opacity: 0.8; }
  .mic { display: flex; align-items: center; gap: 7px; min-height: 18px; }
  .mic .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--faint); flex-shrink: 0; }
  .mic .dot.on { background: var(--muted); box-shadow: 0 0 0 3px color-mix(in srgb, var(--muted) 25%, transparent); }
  .details { flex-wrap: wrap; gap: 14px; }
  .bpmfield { gap: 6px; }
  .bpm { width: 64px; text-align: center; }
  .notes { flex: 1; min-width: 220px; }
  .switch { display: flex; flex-direction: column; gap: 12px; }
  .parts { display: flex; flex-direction: column; gap: 8px; }
  .when { width: 90px; }
  tr.now td { color: var(--text); font-weight: 600; }
  .start { display: flex; flex-direction: column; gap: 18px; }
  .go { gap: 14px; margin-top: 2px; }
  .big-btn { height: 36px; padding: 0 18px; font-size: 14px; }
  .seg .dot { margin-right: 6px; }
</style>
