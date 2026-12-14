<script lang="ts">
  import { api, errorText, type AttributeView, type Instrument, type PastFocus, type Summary, type Total } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { hours, localIso, shortDate } from "../lib/format";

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

  let past = $state<PastFocus[]>([]);
  $effect(() => {
    void store.timer; // refresh on data changes
    api.focusPast().then((p) => (past = p)).catch(() => {});
  });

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
    api.statsSummary(from, to, instrument).then((s) => (summary = s)).catch(() => {});
  });

  let summary = $state<Summary | null>(null);
  // "Practice" was Andante's catch-all, so it isn't a real piece.
  const GENERIC = new Set(["practice", "untagged", "not set"]);
  const isGeneric = (label: string) => GENERIC.has(label.toLowerCase());
  const display = (label: string) => (label.toLowerCase() === "practice" ? "General practice" : label);
  function barClass(label: string): string {
    if (isGeneric(label)) return "generic";
    if (instrument) return instrument;
    if (groupBy !== "tag") return "";
    const insts = new Set(store.tags.filter((t) => t.name === label).map((t) => t.instrument ?? "both"));
    return insts.size === 1 ? [...insts][0] : "";
  }

  const max = $derived(Math.max(1, ...rows.map((r) => r.seconds)));
  const year = new Date().getFullYear();
</script>

<div class="page">
  <div class="page-head"><h1>Stats</h1></div>
  <div class="row controls">
    <select bind:value={range} aria-label="Date range">
      <option value="30d">Last 30 days</option>
      <option value="year">{year}</option>
      <option value="lastyear">{year - 1}</option>
      <option value="all">All time</option>
      <option value="custom">Custom…</option>
    </select>
    {#if range === "custom"}
      <input type="date" bind:value={fromDate} /> <span class="faint">to</span> <input type="date" bind:value={toDate} />
    {/if}
    <div class="seg">
      <button class:on={instrument === null} onclick={() => (instrument = null)}>All</button>
      <button class:on={instrument === "guitar"} onclick={() => (instrument = "guitar")}><span class="dot guitar"></span>Guitar</button>
      <button class:on={instrument === "piano"} onclick={() => (instrument = "piano")}><span class="dot piano"></span>Piano</button>
    </div>
    <span class="spacer"></span>
    <label class="row"><span class="faint small">Group by</span>
      <select bind:value={groupBy}>
        <option value="tag">Tag</option>
        {#each attributes as a}<option value={a.name}>{a.name}</option>{/each}
      </select>
    </label>
  </div>

  {#if summary}
    <div class="stats-row">
      <div class="stat"><div class="label">Time</div><div class="value">{(summary.seconds / 3600).toFixed(summary.seconds >= 360000 ? 0 : 1)}<small>h</small></div></div>
      <div class="stat"><div class="label">Sessions</div><div class="value">{summary.sessions.toLocaleString()}</div></div>
      <div class="stat"><div class="label">Days practiced</div><div class="value">{summary.days.toLocaleString()}</div></div>
      <div class="stat"><div class="label">Average session</div><div class="value">{summary.sessions ? Math.round(summary.seconds / summary.sessions / 60) : 0}<small>min</small></div></div>
    </div>
  {/if}

  <p class="faint small">
    {#if groupBy === "tag"}Pieces share a part's time evenly. Techniques on the same part count its full time, so shares can add up to more than 100%. General practice is the catch-all from Andante.
    {:else}A part with several pieces is split evenly between them. “Not set” is time on pieces with no {groupBy.toLowerCase()} yet.{/if}
  </p>

  <table>
    <thead><tr><th>{groupBy === "tag" ? "Tag" : groupBy}</th><th class="num">Time</th><th class="num">Share</th><th class="barcol"></th></tr></thead>
    <tbody>
      {#each rows as r, i (i)}
        <tr class:generic={isGeneric(r.label)}>
          <td class="lbl">{display(r.label)}</td>
          <td class="num">{hours(r.seconds)}</td>
          <td class="num muted">{(r.share * 100).toFixed(1)}%</td>
          <td class="barcol"><div class="bar {barClass(r.label)}" style="width: max(3px, {(r.seconds / max) * 100}%)"></div></td>
        </tr>
      {:else}
        <tr><td colspan="4" class="muted">No practice in this range.</td></tr>
      {/each}
    </tbody>
  </table>
  {#if error}<p class="error">{error}</p>{/if}

  {#if past.length}
    <section class="past">
      <h3>Past focuses</h3>
      <table>
        <tbody>
          {#each past as p (p.focus.id)}
            <tr>
              <td><span class="dot {p.focus.instrument ?? "both"}"></span>{p.focus.name}</td>
              <td class="muted nowrap tnum">{shortDate(p.focus.started_at)} – {shortDate(p.focus.ended_at ?? p.focus.started_at)}</td>
              <td class="num">{hours(p.seconds)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
</div>

<style>
  .controls { flex-wrap: wrap; }
  .seg .dot { margin-right: 6px; }
  .stats-row { padding: 4px 0 2px; }
  .barcol { width: 42%; }
  .bar { height: 6px; border-radius: 2px; background: var(--accent); opacity: 0.9; }
  .bar.guitar { background: var(--guitar); }
  .bar.piano { background: var(--piano); }
  .bar.both, .bar:not(.guitar):not(.piano):not(.generic) { background: var(--neutral-bar); }
  .bar.generic { background: var(--line-strong); }
  .past { display: flex; flex-direction: column; gap: 8px; margin-top: 12px; }
  .past .dot { margin-right: 9px; vertical-align: 1px; }
  .past td.muted { width: 200px; }
  .past td.num { width: 90px; }
  tr.generic .lbl { color: var(--muted); font-style: italic; }
</style>
