<script lang="ts">
  // Quick switcher: opened by the global hotkey from any app.
  // Type to filter, Enter starts or switches, Shift+Enter or comma adds another
  // tag (e.g. a piece plus "slide"), Option+Enter retags the running segment
  // instead of starting a new one, Tab switches instrument, Esc closes.
  import { listen } from "@tauri-apps/api/event";
  import { api, errorText, type Instrument, type Kind, type TagSummary } from "./lib/api";
  import { clock, weekStartIso } from "./lib/format";
  import { rank } from "./lib/fuzzy";
  import { refresh, segmentElapsed, store, tagLabel, tagName } from "./lib/store.svelte";

  let query = $state("");
  let chips = $state<string[]>([]);
  let highlighted = $state(0);
  let error = $state("");
  let input: HTMLInputElement;
  let chosenInstrument = $state<Instrument>((localStorage.getItem("instrument") as Instrument) ?? "guitar");

  const active = $derived(store.timer?.active ?? null);
  const instrument = $derived<Instrument>(active?.instrument ?? chosenInstrument);

  // Items of the active focus for this instrument, in focus order.
  let focusIds = $state<string[]>([]);
  $effect(() => {
    void store.timer;
    const inst = instrument;
    api.focusView(inst, weekStartIso())
      .then((v) => { if (inst === instrument) focusIds = v?.focus.item_ids ?? []; })
      .catch(() => (focusIds = []));
  });

  type Item =
    | { type: "untagged" }
    | { type: "tag"; tag: TagSummary }
    | { type: "create"; name: string; kind: Kind };

  const items = $derived.by<Item[]>(() => {
    const pool = store.tags.filter(
      (t) => !t.archived && !chips.includes(t.id) && (t.instrument === null || t.instrument === instrument),
    );
    const q = query.trim();
    // With no query: focus items first in focus order, then most-recent first.
    const ranked = q
      ? rank(q, pool, (t) => t.name)
      : [
          ...focusIds.flatMap((id) => pool.filter((t) => t.id === id)),
          ...pool.filter((t) => !focusIds.includes(t.id)),
        ];
    const out: Item[] = ranked.slice(0, 8).map((tag) => ({ type: "tag", tag }));
    // With nothing typed, Enter starts (or switches to) an untagged part.
    if (!q && chips.length === 0) out.unshift({ type: "untagged" });
    const exact = store.tags.some(
      (t) => t.name.toLowerCase() === q.toLowerCase() && (t.instrument === null || t.instrument === instrument),
    );
    if (q && !exact) {
      out.push({ type: "create", name: q, kind: "piece" });
      out.push({ type: "create", name: q, kind: "technique" });
    }
    return out;
  });

  $effect(() => {
    if (highlighted >= items.length) highlighted = Math.max(0, items.length - 1);
  });

  function reset() {
    query = "";
    chips = [];
    highlighted = 0;
    error = "";
    queueMicrotask(() => input?.focus());
  }

  listen("switcher-opened", () => {
    refresh();
    reset();
  });

  async function resolve(item: Item | undefined): Promise<string | null> {
    if (!item || item.type === "untagged") return null;
    if (item.type === "tag") return item.tag.id;
    return api.tagCreate(item.name, instrument, item.kind);
  }

  async function addChip() {
    const id = await resolve(items[highlighted]);
    if (id && !chips.includes(id)) chips = [...chips, id];
    query = "";
    highlighted = 0;
  }

  async function commit(retag: boolean) {
    try {
      error = "";
      const id = query.trim() || chips.length === 0 ? await resolve(items[highlighted]) : null;
      const ids = [...chips, ...(id && !chips.includes(id) ? [id] : [])];
      if (active) {
        if (retag) await api.timerRetag(ids);
        else await api.timerSwitch(ids);
      } else {
        await api.timerStart(instrument, ids);
      }
      await api.switcherHide();
      reset();
    } catch (e) {
      error = errorText(e);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      api.switcherHide();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      highlighted = Math.min(items.length - 1, highlighted + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      highlighted = Math.max(0, highlighted - 1);
    } else if (e.key === "Tab") {
      e.preventDefault();
      if (!active) {
        chosenInstrument = instrument === "guitar" ? "piano" : "guitar";
        localStorage.setItem("instrument", chosenInstrument);
        chips = [];
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (e.shiftKey) addChip();
      else commit(e.altKey);
    } else if (e.key === "," && query.trim()) {
      e.preventDefault();
      addChip();
    } else if (e.key === "Backspace" && !query && chips.length) {
      chips = chips.slice(0, -1);
    }
  }

  async function togglePause() {
    if (!active) return;
    const paused = !active.segments[active.segments.length - 1].running_since;
    await (paused ? api.timerResume() : api.timerPause());
  }

  async function stop() {
    await api.switcherHide();
    await api.timerStop();
  }

  const current = $derived(active ? active.segments[active.segments.length - 1] : null);
</script>

<div class="wrap">
  <div class="status row">
    {#if active && current}
      <span class="live-dot" class:paused={!current.running_since}></span>
      <span class="now">{tagLabel(current.tag_ids)}</span>
      <span class="muted">{clock(segmentElapsed(current, store.tick + store.skew))}</span>
      <span class="spacer"></span>
      <button class="ghost" onclick={togglePause}>{current.running_since ? "Pause" : "Resume"}</button>
      <button class="ghost" onclick={stop}>Stop</button>
    {:else}
      <span class="faint small">New session</span>
      <span class="spacer"></span>
      <div class="seg" title="Tab switches instrument">
        <button class:on={instrument === "guitar"} onclick={() => { chosenInstrument = "guitar"; localStorage.setItem("instrument", "guitar"); }}><span class="dot guitar"></span>Guitar</button>
        <button class:on={instrument === "piano"} onclick={() => { chosenInstrument = "piano"; localStorage.setItem("instrument", "piano"); }}><span class="dot piano"></span>Piano</button>
      </div>
    {/if}
  </div>

  <div class="field row">
    {#each chips as id (id)}
      <span class="chip {store.tags.find((t) => t.id === id)?.kind ?? "piece"}">{tagName(id)}<button aria-label="Remove {tagName(id)}" onclick={() => (chips = chips.filter((c) => c !== id))}>×</button></span>
    {/each}
    <!-- svelte-ignore a11y_autofocus -->
    <input
      bind:this={input}
      bind:value={query}
      onkeydown={onKey}
      oninput={() => (highlighted = 0)}
      placeholder={active ? "Switch to…" : "What are you practicing?"}
      autofocus
      spellcheck="false"
      autocomplete="off"
    />
  </div>

  <ul>
    {#each items as item, i (item.type === "tag" ? item.tag.id : item.type === "untagged" ? "untagged" : `create-${item.kind}`)}
      <li class:hl={i === highlighted}>
        <button class="item" onmouseenter={() => (highlighted = i)} onclick={() => { highlighted = i; commit(false); }}>
          {#if item.type === "untagged"}
            <span class="dot"></span><span>{active ? "Switch to untagged" : "Start untagged"}</span><span class="faint small">tag it later</span>
          {:else if item.type === "tag"}
            <span class="dot {item.tag.instrument ?? "both"}"></span>
            <span>{item.tag.name}</span>
            {#if item.tag.kind !== "piece"}<span class="kind-badge">{item.tag.kind}</span>{/if}
            <span class="spacer"></span>
            {#if item.tag.values.find((v) => v.attribute === "Artist")}
              <span class="muted small">{item.tag.values.find((v) => v.attribute === "Artist")?.value}</span>
            {/if}
          {:else}
            <span class="muted">Create {item.kind}</span>&nbsp;<span>“{item.name}”</span>
          {/if}
        </button>
      </li>
    {:else}
      <li class="muted empty">Type a piece or technique. New names can be created here.</li>
    {/each}
  </ul>

  {#if error}<div class="error pad">{error}</div>{/if}

  <div class="hints muted">
    <span><span class="kbd">↵</span> {active ? "switch" : "start"}</span>
    <span><span class="kbd">⇧↵</span> or <span class="kbd">,</span> add another tag</span>
    {#if active}<span><span class="kbd">⌥↵</span> retag current</span>{:else}<span><span class="kbd">tab</span> instrument</span>{/if}
    <span><span class="kbd">esc</span> close</span>
  </div>
</div>

<style>
  :global(body) { background: #1c1c1f; overflow: hidden; }
  .wrap { display: flex; flex-direction: column; height: 100vh; }
  .status { padding: 10px 14px; border-bottom: 1px solid var(--line); min-height: 46px; }
  .now { font-weight: 600; }
  .live-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  .live-dot.paused { background: var(--warn); }
  .field { padding: 10px 14px; flex-wrap: wrap; border-bottom: 1px solid var(--line); }
  .field input { flex: 1; min-width: 160px; height: 36px; border: 0; background: transparent; font-size: 20px; padding: 0; outline: none; }
  ul { list-style: none; margin: 0; padding: 6px; flex: 1; overflow-y: auto; }
  li.hl .item { background: var(--hover); }
  .item { display: flex; width: 100%; height: 34px; gap: 9px; justify-content: flex-start; text-align: left; border: 0; background: transparent; padding: 0 10px; border-radius: 7px; }
  .item:hover:not(:disabled) { background: transparent; }
  .seg .dot { margin-right: 6px; }
  .small { font-size: 12px; }
  .empty { padding: 12px; }
  .pad { padding: 0 14px 8px; }
  .hints { display: flex; gap: 14px; padding: 8px 14px; border-top: 1px solid var(--line); font-size: 12px; }
</style>
