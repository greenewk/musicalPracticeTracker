<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, errorText, type ListenSettings, type ListenStatus } from "../lib/api";

  let hotkey = $state("");
  let recording = $state(false);
  let message = $state("");
  let error = $state("");
  api.hotkeyGet().then((h) => (hotkey = h));

  // Auto-pause
  let listen = $state<ListenSettings | null>(null);
  let mic = $state<ListenStatus | null>(null);
  api.listenSettingsGet().then((l) => (listen = l));
  $effect(() => {
    const poll = () => api.listenStatus().then((m) => (mic = m)).catch(() => {});
    poll();
    const id = setInterval(poll, 250);
    return () => clearInterval(id);
  });
  async function saveListen() {
    if (!listen) return;
    try {
      listen = await api.listenSettingsSet($state.snapshot(listen));
      error = "";
    } catch (e) {
      error = errorText(e);
    }
  }
  // Meter scale: -80 dB (left) to -10 dB (right).
  const pct = (db: number) => Math.max(0, Math.min(100, ((db + 80) / 70) * 100));

  function record(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return;
    const mods = [e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
    if (!mods.length) {
      error = "Use at least one modifier key (⌃, ⌥, ⇧ or ⌘).";
      return;
    }
    const accel = [...mods, e.code].join("+");
    recording = false;
    api.hotkeySet(accel).then(() => { hotkey = accel; message = "Shortcut saved."; error = ""; }).catch((x) => (error = errorText(x)));
  }

  function pretty(h: string) {
    return h.replace("Control", "⌃").replace("Alt", "⌥").replace("Shift", "⇧").replace(/Super|Command|Meta/, "⌘").replace(/Key([A-Z])/, "$1").replace(/Digit(\d)/, "$1").replaceAll("+", " ");
  }

  async function exportAs(format: "csv" | "json") {
    error = "";
    const stamp = new Date().toISOString().slice(0, 10);
    const path = await save({ defaultPath: `practice-${stamp}.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    try {
      const n = await api.exportData(path, format);
      message = format === "csv" ? `Exported ${n.toLocaleString()} rows.` : "Exported everything as JSON.";
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<svelte:window onkeydown={record} />

<div class="page">
  <div class="page-head"><h1>Settings</h1></div>
  <section>
    <h2>Quick switcher shortcut</h2>
    <p class="muted">Opens the switcher from any app.</p>
    <div class="row">
      <span class="kbd big">{recording ? "Press the new shortcut…" : pretty(hotkey)}</span>
      <button onclick={() => { recording = !recording; error = ""; message = ""; }}>{recording ? "Cancel" : "Change"}</button>
    </div>
  </section>
  <section>
    <h2>Auto-pause</h2>
    <p class="muted">Pauses the timer when you stop playing, and leaves out the quiet stretch. It only measures loudness while a session runs. No audio is recorded or saved.</p>
    {#if listen}
      <label class="check"><input type="checkbox" bind:checked={listen.enabled} onchange={saveListen} /> Listen for playing during sessions</label>
      {#if listen.enabled}
        <div class="row">
          <span>Pause after</span>
          <select bind:value={listen.pause_after_seconds} onchange={saveListen}>
            {#each [1, 2, 3, 5, 10] as m}<option value={m * 60}>{m} min of quiet</option>{/each}
          </select>
          <span class="gap"></span>
          <span>Sensitivity</span>
          <select bind:value={listen.sensitivity} onchange={saveListen}>
            <option value="low">Low (only loud playing counts)</option>
            <option value="normal">Normal</option>
            <option value="high">High (quiet playing counts)</option>
          </select>
        </div>
        <label class="check"><input type="checkbox" bind:checked={listen.auto_resume} onchange={saveListen} /> Resume when I start playing again</label>
        {#if mic?.error}
          <p class="error">{mic.error}</p>
        {:else if mic?.listening && mic.reading}
          {@const r = mic.reading}
          <div class="meter" title="Microphone level. The line is where sound counts as playing.">
            <div class="fill" class:sound={r.level_db >= r.threshold_db} style:width="{pct(r.level_db)}%"></div>
            <div class="mark" style:left="{pct(r.threshold_db)}%"></div>
          </div>
          <p class="faint small">{r.level_db >= r.threshold_db ? "Hearing you play." : `Quiet for ${Math.floor(r.quiet_seconds)} s.`} Play a little and check the bar passes the line; if it doesn't, raise the sensitivity.</p>
        {:else}
          <p class="faint small">A level meter shows here while a session runs, so you can check the sensitivity.</p>
        {/if}
      {/if}
    {/if}
  </section>
  <section>
    <h2>Export</h2>
    <p class="muted">Your data, in formats any tool can read.</p>
    <div class="row"><button onclick={() => exportAs("csv")}>Export CSV (one row per part)</button><button onclick={() => exportAs("json")}>Export everything (JSON)</button></div>
  </section>
  {#if message}<p class="muted">{message}</p>{/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .page { max-width: 640px; gap: 0; }
  .page-head { margin-bottom: 8px; }
  section { display: flex; flex-direction: column; gap: 8px; padding: 18px 0; border-bottom: 1px solid var(--line); }
  .big { font-size: 15px; padding: 4px 10px; }
  .gap { width: 12px; }
  .meter { position: relative; height: 8px; border-radius: 4px; background: var(--surface-2); overflow: hidden; max-width: 420px; }
  .meter .fill { height: 100%; background: var(--faint); transition: width 0.12s linear; }
  .meter .fill.sound { background: var(--text); }
  .meter .mark { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--warn); }
</style>
