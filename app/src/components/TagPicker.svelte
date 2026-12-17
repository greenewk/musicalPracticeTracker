<script lang="ts">
  // Chips plus a type-ahead for choosing several tags.
  import { api, errorText, type Instrument, type Kind } from "../lib/api";
  import { rank } from "../lib/fuzzy";
  import { store, tagName } from "../lib/store.svelte";

  let { selected = $bindable<string[]>([]), instrument, placeholder = "Add tag…", wide = false }: {
    selected: string[];
    instrument: Instrument | null;
    placeholder?: string;
    wide?: boolean;
  } = $props();

  let query = $state("");
  let open = $state(false);
  let hl = $state(0);
  let error = $state("");

  const kindOf = (id: string) => store.tags.find((t) => t.id === id)?.kind ?? "piece";
  const instOf = (id: string | undefined) => store.tags.find((t) => t.id === id)?.instrument ?? "both";

  type Opt = { id?: string; name: string; create?: Kind };
  const options = $derived.by<Opt[]>(() => {
    const q = query.trim();
    const pool = store.tags.filter(
      (t) => !t.archived && !selected.includes(t.id) && (!instrument || !t.instrument || t.instrument === instrument),
    );
    const ranked = (q ? rank(q, pool, (t) => t.name) : pool).slice(0, 8);
    const out: Opt[] = ranked.map((t) => ({ id: t.id, name: t.name }));
    if (q && !store.tags.some((t) => t.name.toLowerCase() === q.toLowerCase())) {
      out.push({ name: q, create: "piece" }, { name: q, create: "technique" });
    }
    return out;
  });

  async function choose(o: Opt | undefined) {
    if (!o) return;
    try {
      const id = o.id ?? (await api.tagCreate(o.name, instrument, o.create ?? "piece"));
      if (!selected.includes(id)) selected = [...selected, id];
      query = "";
      hl = 0;
      error = "";
    } catch (e) {
      error = errorText(e);
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown") { e.preventDefault(); hl = Math.min(options.length - 1, hl + 1); open = true; }
    else if (e.key === "ArrowUp") { e.preventDefault(); hl = Math.max(0, hl - 1); }
    else if (e.key === "Enter") { e.preventDefault(); if (query.trim()) choose(options[hl]); }
    else if (e.key === "Escape") { open = false; }
    else if (e.key === "Backspace" && !query && selected.length) selected = selected.slice(0, -1);
  }
</script>

<div class="picker" class:wide>
  {#each selected as id (id)}
    <span class="chip {kindOf(id)}">{tagName(id)}<button aria-label="Remove {tagName(id)}" onclick={() => (selected = selected.filter((x) => x !== id))}>×</button></span>
  {/each}
  <div class="ta">
    <input
      bind:value={query}
      onkeydown={key}
      onfocus={() => (open = true)}
      onblur={() => setTimeout(() => (open = false), 150)}
      oninput={() => { open = true; hl = 0; }}
      {placeholder}
      spellcheck="false"
    />
    {#if open && options.length && query.trim()}
      <ul>
        {#each options as o, i}
          <li><button class:hl={i === hl} onmousedown={(e) => { e.preventDefault(); choose(o); }}>
            {#if o.create}<span class="muted">Create {o.create}</span> “{o.name}”{:else}<span class="dot {instOf(o.id)}"></span>{o.name}{#if kindOf(o.id ?? "") !== "piece"}<span class="kind-badge">{kindOf(o.id ?? "")}</span>{/if}{/if}
          </button></li>
        {/each}
      </ul>
    {/if}
  </div>
  {#if error}<span class="error">{error}</span>{/if}
</div>

<style>
  .picker { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .ta { position: relative; }
  .wide .ta { flex: 1; min-width: 260px; }
  .wide .ta input { width: 100%; height: 36px; font-size: 15px; }
  .ta input { width: 260px; }
  ul { position: absolute; z-index: 20; top: 100%; left: 0; min-width: 280px; list-style: none; margin: 4px 0 0; padding: 4px;
    background: #24242a; border: 1px solid var(--line-strong); border-radius: 10px; box-shadow: 0 12px 32px #000a; }
  li button { width: 100%; justify-content: flex-start; gap: 8px; height: 30px; border: 0; background: transparent; padding: 0 8px; border-radius: 6px; }
  li button.hl, li button:hover:not(:disabled) { background: var(--hover); }
</style>
