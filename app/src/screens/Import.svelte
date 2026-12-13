<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errorText, type ImportPreview, type ImportReport, type Instrument, type MergeSuggestion } from "../lib/api";

  let path = $state<string | null>(null);
  let instrument = $state<Instrument>("guitar");
  let preview = $state<ImportPreview | null>(null);
  let accepted = $state<boolean[]>([]);
  let swapped = $state<boolean[]>([]);
  let report = $state<ImportReport | null>(null);
  let busy = $state(false);
  let error = $state("");

  async function choose() {
    error = "";
    report = null;
    const p = await open({ multiple: false, filters: [{ name: "Andante export", extensions: ["csv"] }] });
    if (!p || Array.isArray(p)) return;
    path = p;
    instrument = /piano/i.test(p) ? "piano" : "guitar";
    try {
      preview = await api.importPreview(p);
      accepted = preview.suggestions.map((s) => s.reason.type === "same_name");
      swapped = preview.suggestions.map(() => false);
    } catch (e) {
      error = errorText(e);
      preview = null;
    }
  }

  const pair = (s: MergeSuggestion, i: number) => (swapped[i] ? { keep: s.merge, merge: s.keep } : { keep: s.keep, merge: s.merge });

  async function run() {
    if (!path || !preview) return;
    busy = true;
    error = "";
    try {
      const merges: Record<string, string> = {};
      preview.suggestions.forEach((s, i) => {
        if (accepted[i]) {
          const p = pair(s, i);
          merges[p.merge] = p.keep;
        }
      });
      report = await api.importCommit(path, instrument, merges);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="page">
  <h1>Import from Andante</h1>
  <p class="muted">In Andante, export each instrument's journal as CSV, then import the files here one at a time. Mood and focus are skipped. Importing the same file again adds nothing.</p>
  <div class="row"><button onclick={choose}>Choose CSV file…</button>{#if path}<span class="muted path">{path}</span>{/if}</div>

  {#if preview}
    <div class="card">
      <div class="row">
        <strong>{preview.rows.toLocaleString()} sessions</strong>
        <span class="muted">· {Math.round(preview.minutes / 60).toLocaleString()} hours · {preview.titles} titles · {preview.first} to {preview.last}</span>
        <span class="spacer"></span>
        <label class="row">Instrument
          <select bind:value={instrument}><option value="guitar">Guitar</option><option value="piano">Piano</option></select>
        </label>
      </div>
    </div>

    {#if preview.suggestions.length}
      <h2>Possible duplicates</h2>
      <p class="muted">Tick the pairs that are the same piece. Titles that differ only in capitals, spaces or quote marks are combined automatically. Use ⇄ to keep the other spelling.</p>
      <table>
        <thead><tr><th></th><th>Keep</th><th></th><th>Merge in</th><th></th></tr></thead>
        <tbody>
          {#each preview.suggestions as s, i}
            {@const p = pair(s, i)}
            <tr>
              <td><input type="checkbox" bind:checked={accepted[i]} disabled={s.reason.type === "same_name"} /></td>
              <td>{p.keep}</td>
              <td><button class="ghost" title="Keep the other spelling" onclick={() => (swapped[i] = !swapped[i])}>⇄</button></td>
              <td>{p.merge}</td>
              <td class="muted">{s.reason.type === "same_name" ? "same name" : "similar spelling"}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}

    <div class="row"><button class="primary" disabled={busy} onclick={run}>{busy ? "Importing…" : `Import as ${instrument}`}</button></div>
  {/if}

  {#if report}
    <div class="card">
      <strong>Imported {report.inserted.toLocaleString()} sessions</strong>
      <span class="muted"> ({Math.round(report.minutes / 60).toLocaleString()} hours in the file{report.already_imported ? `, ${report.already_imported} were already imported` : ""}{report.merges_applied ? `, ${report.merges_applied} retitled by merges` : ""}).</span>
      <p class="muted">Next, open Tags to set kinds (technique, concept) and details like artist and key.</p>
    </div>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 12px; max-width: 900px; }
  .path { font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  p { margin: 0; }
</style>
