<script lang="ts">
  import { api, errorText, type AttributeView, type Instrument, type Total } from "../lib/api";
  import { hours, localIso } from "../lib/format";

  type Range = "30d" | "year" | "lastyear" | "all" | "custom";
  let groupBy = $state("tag");
  let range = $state<Range>("year");
  let instrument = $state<Instrument | null>(null);
  let fromDate = $state("");
  let toDate = $state("");
  let rows = $state<Total[]>([]);
  let attributes = $state<AttributeView[]>([]);
  let error = $state("");
  api.attributes().then((a) => (attributes = a));

  function bounds(): [string | null, string | null] {
    const now = new Date();
    const y = now.getFullYear();
    switch (range) {
      case "30d": return [localIso(new Date(Date.now() - 30 * 86400000)), null];
      case "year": return [localIso(new Date(y, 0, 1)), localIso(new Date(y + 1, 0, 1))];
      case "lastyear": return [localIso(new Date(y - 1, 0, 1)), localIso(new Date(y, 0, 1))];
      case "custom": return [fromDate ? localIso(new Date(fromDate + "T00:00")) : null, toDate ? localIso(new Date(new Date(toDate + "T00:00").getTime() + 86400000)) : null];
      default: return [null, null];
    }
  }

  $effect(() => {
    void groupBy; void range; void instrument; void fromDate; void toDate;
    const [from, to] = bounds();
    api.stats(groupBy, from, to, instrument).then((r) => { rows = r; error = ""; }).catch((e) => (error = errorText(e)));
  });

  const total = $derived(rows.reduce((s, r) => s + (groupBy === "tag" ? 0 : r.seconds), 0));
  const max = $derived(Math.max(1, ...rows.map((r) => r.seconds)));
  const year = new Date().getFullYear();
</script>

<div class="page">
  <h1>Stats</h1>
  <div class="row controls">
    <label class="row">Group by
      <select bind:value={groupBy}>
        <option value="tag">Tag</option>
        {#each attributes as a}<option value={a.name}>{a.name}</option>{/each}
      </select>
    </label>
    <select bind:value={range}>
      <option value="30d">Last 30 days</option>
      <option value="year">{year}</option>
      <option value="lastyear">{year - 1}</option>
      <option value="all">All time</option>
      <option value="custom">Custom…</option>
    </select>
    {#if range === "custom"}
      <input type="date" bind:value={fromDate} /> to <input type="date" bind:value={toDate} />
    {/if}
    <div class="seg">
      <button class:on={instrument === null} onclick={() => (instrument = null)}>All</button>
      <button class:on={instrument === "guitar"} onclick={() => (instrument = "guitar")}>Guitar</button>
      <button class:on={instrument === "piano"} onclick={() => (instrument = "piano")}>Piano</button>
    </div>
  </div>

  {#if groupBy !== "tag" && total}<p class="muted">{hours(total)} in total. A part with several pieces is split evenly between them.</p>{/if}
  {#if groupBy === "tag"}<p class="muted">Pieces share a part's time evenly. Techniques on the same part count its full time, so they can add up to more than 100%.</p>{/if}

  <table>
    <thead><tr><th>{groupBy === "tag" ? "Tag" : groupBy}</th><th class="num">Time</th><th class="num">Share</th><th class="barcol"></th></tr></thead>
    <tbody>
      {#each rows as r (r.label)}
        <tr>
          <td class:muted={r.label === "Not set" || r.label === "Untagged"}>{r.label}</td>
          <td class="num">{hours(r.seconds)}</td>
          <td class="num">{(r.share * 100).toFixed(1)}%</td>
          <td class="barcol"><div class="bar" style="width: {(r.seconds / max) * 100}%"></div></td>
        </tr>
      {:else}
        <tr><td colspan="4" class="muted">No practice in this range.</td></tr>
      {/each}
    </tbody>
  </table>
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 12px; max-width: 900px; }
  .controls { flex-wrap: wrap; }
  .barcol { width: 40%; }
  .bar { height: 10px; border-radius: 5px; background: var(--accent); min-width: 2px; }
  p { margin: 0; }
</style>
