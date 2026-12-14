<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, errorText } from "../lib/api";

  let hotkey = $state("");
  let recording = $state(false);
  let message = $state("");
  let error = $state("");
  api.hotkeyGet().then((h) => (hotkey = h));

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
</style>
