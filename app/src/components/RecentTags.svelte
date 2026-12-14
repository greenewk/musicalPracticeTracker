<script lang="ts">
  // One-click chips for recently practiced pieces on this instrument.
  import type { Instrument } from "../lib/api";
  import { store } from "../lib/store.svelte";

  let { instrument, selected = $bindable<string[]>([]), exclude = [], limit = 8 }: {
    instrument: Instrument;
    selected: string[];
    exclude?: string[];
    limit?: number;
  } = $props();

  // store.tags is already sorted most recently practiced first.
  const recent = $derived(
    store.tags
      .filter((t) => !t.archived && t.last_practiced && t.kind === "piece" && (!t.instrument || t.instrument === instrument) && !exclude.includes(t.id))
      .slice(0, limit),
  );

  function toggle(id: string) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }
</script>

{#if recent.length}
  <div class="recent">
    <span class="label">Recent</span>
    <div class="chips">
      {#each recent as t (t.id)}
        <button class="chip" class:picked={selected.includes(t.id)} onclick={() => toggle(t.id)}>{t.name}</button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .recent { display: flex; flex-direction: column; gap: 8px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 28px; padding: 0 11px; background: transparent; border: 1px solid var(--line-strong); color: var(--muted); }
  .chip:hover:not(:disabled) { color: var(--text); background: var(--hover); }
  .chip.picked { background: #303037; border-color: transparent; color: var(--text); }
</style>
