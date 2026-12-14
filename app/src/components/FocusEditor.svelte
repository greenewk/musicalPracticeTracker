<script lang="ts">
  // Sheet for setting or editing a focus: name, ordered items, Finish, and the
  // list of past focuses.
  import { api, errorText, type FocusView, type Instrument, type PastFocus } from "../lib/api";
  import { hours, shortDate } from "../lib/format";
  import { store, tagName } from "../lib/store.svelte";
  import { untrack } from "svelte";
  import TagPicker from "./TagPicker.svelte";

  let { instrument, view, onclose }: {
    instrument: Instrument;
    view: FocusView | null;
    onclose: () => void;
  } = $props();

  // Snapshot of the focus being edited; the panel's view may refresh underneath.
  const initial = untrack(() => ({ focus: view?.focus ?? null, instrument }));
  let focusId = $state<string | null>(initial.focus?.id ?? null);
  let originalName = $state(initial.focus?.name ?? "");
  let focusInstrument = $state<Instrument | null>(initial.focus ? initial.focus.instrument : initial.instrument);
  let name = $state(initial.focus?.name ?? "");
  let items = $state<string[]>(initial.focus ? [...initial.focus.item_ids] : []);
  let savedItems = $state<string[]>(initial.focus ? [...initial.focus.item_ids] : []);
  let confirmDiscard = $state(false);
  let adding = $state<string[]>([]);
  let stage = $state<"edit" | "confirm" | "finished">("edit");
  let finishedName = $state("");
  let past = $state<PastFocus[]>([]);
  let error = $state("");
  let busy = $state(false);
  let nameInput: HTMLInputElement | undefined = $state();

  const loadPast = () => api.focusPast().then((p) => (past = p)).catch(() => {});
  loadPast();
  $effect(() => {
    if (!focusId) nameInput?.focus();
  });

  // Tags chosen in the picker join the end of the list.
  $effect(() => {
    if (!adding.length) return;
    const fresh = adding.filter((id) => !items.includes(id));
    items = [...items, ...fresh];
    adding = [];
  });

  const kindOf = (id: string) => store.tags.find((t) => t.id === id)?.kind ?? "piece";

  function move(i: number, by: number) {
    const j = i + by;
    if (j < 0 || j >= items.length) return;
    const next = [...items];
    [next[i], next[j]] = [next[j], next[i]];
    items = next;
  }
  const remove = (id: string) => (items = items.filter((x) => x !== id));

  async function act(f: () => Promise<unknown>) {
    busy = true;
    error = "";
    try {
      await f();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const dirty = $derived(
    name.trim() !== originalName.trim() ||
      items.length !== savedItems.length ||
      items.some((id, i) => id !== savedItems[i]),
  );

  // Writes pending name and item edits to an existing focus.
  async function persist(id: string) {
    if (name.trim() !== originalName) await api.focusRename(id, name);
    await api.focusSetItems(id, items);
    originalName = name.trim();
    savedItems = [...items];
  }

  const save = () => act(async () => {
    if (focusId) {
      await persist(focusId);
    } else {
      await api.focusCreate(name, focusInstrument, items);
    }
    onclose();
  });

  const finish = () => act(async () => {
    if (!focusId) return;
    await persist(focusId);
    await api.focusFinish(focusId);
    finishedName = originalName;
    stage = "finished";
    await loadPast();
  });

  function startNew() {
    focusId = null;
    originalName = "";
    focusInstrument = instrument;
    name = "";
    items = [];
    savedItems = [];
    stage = "edit";
  }

  function onKey(e: KeyboardEvent) {
    // Escape in the tag picker closes its list, not the sheet.
    if (e.key !== "Escape" || (e.target as HTMLElement | null)?.closest?.(".picker")) return;
    if (stage !== "finished" && dirty && !confirmDiscard) confirmDiscard = true;
    else onclose();
  }
  const instLabel = (i: Instrument | null) => (i === "guitar" ? "Guitar" : i === "piano" ? "Piano" : "Guitar and piano");
</script>

<svelte:window onkeydown={onKey} />

<div class="backdrop">
  <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="focus-sheet-title">
    <div class="row top">
      <h2 id="focus-sheet-title">{stage === "finished" ? "Focus finished" : focusId ? "Edit focus" : "Set a focus"}</h2>
      <span class="spacer"></span>
      {#if focusInstrument}<span class="inst {focusInstrument}">{instLabel(focusInstrument)}</span>
      {:else}<span class="muted small">{instLabel(null)}</span>{/if}
    </div>

    {#if stage === "finished"}
      <p class="muted">{finishedName} is now under past focuses.</p>
      <div class="row actions">
        <button onclick={startNew}>Start a new focus</button>
        <span class="spacer"></span>
        <button class="ghost" onclick={onclose}>Close</button>
      </div>
    {:else}
      <label class="field">
        <span class="label">Name</span>
        <input bind:this={nameInput} bind:value={name} placeholder="e.g. Ragtime left hand" spellcheck="false"
          onkeydown={(e) => { if (e.key === "Enter" && name.trim()) save(); }} />
      </label>

      <div class="field">
        <span class="label">Items</span>
        {#if items.length}
          <ol class="items">
            {#each items as id, i (id)}
              <li>
                <span class="pos faint tnum">{i + 1}</span>
                <span class="chip {kindOf(id)}">{tagName(id)}</span>
                <span class="spacer"></span>
                <button class="ghost icon" aria-label="Move {tagName(id)} up" title="Move up" disabled={i === 0} onclick={() => move(i, -1)}>↑</button>
                <button class="ghost icon" aria-label="Move {tagName(id)} down" title="Move down" disabled={i === items.length - 1} onclick={() => move(i, 1)}>↓</button>
                <button class="ghost danger icon" aria-label="Remove {tagName(id)}" title="Remove" onclick={() => remove(id)}>×</button>
              </li>
            {/each}
          </ol>
        {/if}
        <TagPicker bind:selected={adding} instrument={focusInstrument} placeholder="Add a piece or technique…" />
      </div>

      {#if error}<p class="error small">{error}</p>{/if}

      {#if confirmDiscard}
        <div class="row discard">
          <span class="muted small">Discard your changes?</span>
          <button onclick={onclose}>Discard</button>
          <button class="ghost" onclick={() => (confirmDiscard = false)}>Keep editing</button>
        </div>
      {/if}

      <div class="row actions">
        {#if focusId}
          {#if stage === "confirm"}
            <span class="muted small">Finish {originalName}?</span>
            <button disabled={busy} onclick={finish}>Finish</button>
            <button class="ghost" onclick={() => (stage = "edit")}>Keep</button>
          {:else}
            <button class="ghost flush" onclick={() => (stage = "confirm")}>Finish focus…</button>
          {/if}
        {/if}
        <span class="spacer"></span>
        <button class="ghost" onclick={onclose}>Cancel</button>
        <button class="primary" disabled={busy || !name.trim()} onclick={save}>Save</button>
      </div>
    {/if}

    {#if past.length}
      <hr class="divider" />
      <div class="field">
        <span class="label">Past focuses</span>
        <table class="past">
          <tbody>
            {#each past as p (p.focus.id)}
              <tr>
                <td class="pname"><span class="dot {p.focus.instrument ?? "both"}"></span>{p.focus.name}</td>
                <td class="muted nowrap tnum">{shortDate(p.focus.started_at)} – {shortDate(p.focus.ended_at ?? p.focus.started_at)}</td>
                <td class="num tnum">{hours(p.seconds)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, 0.55); display: flex; justify-content: center; align-items: flex-start; padding: 64px 24px 24px; }
  .sheet {
    width: 100%; max-width: 540px; max-height: calc(100vh - 96px); overflow-y: auto;
    display: flex; flex-direction: column; gap: 16px; padding: 20px 22px;
    background: var(--surface); border: 1px solid var(--line-strong); border-radius: 12px; box-shadow: 0 24px 60px #000c;
  }
  .top { min-height: 24px; }
  .field { display: flex; flex-direction: column; gap: 8px; }
  .field input { width: 100%; }
  .items { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--line); }
  .items li { display: flex; align-items: center; gap: 10px; height: 38px; border-bottom: 1px solid var(--line); }
  .pos { width: 14px; text-align: right; font-size: 12px; }
  .icon { width: 28px; height: 26px; padding: 0; font-size: 14px; }
  .icon:disabled { opacity: 0.25; }
  .actions { gap: 8px; }
  .flush { margin-left: -12px; }
  .past td { padding: 7px 0; }
  .past td + td { padding-left: 16px; }
  .pname .dot { margin-right: 8px; vertical-align: 1px; }
</style>
