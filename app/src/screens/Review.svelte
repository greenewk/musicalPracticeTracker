<script lang="ts">
  import { api, errorText, type Draft } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import SessionEditor from "../components/SessionEditor.svelte";

  let { onDone }: { onDone: () => void } = $props();
  let draft = $state<Draft | null>(null);
  let error = $state("");
  let confirmDiscard = $state(false);

  $effect(() => {
    if (!draft && store.timer?.draft) draft = structuredClone($state.snapshot(store.timer.draft));
  });

  const untagged = $derived(draft?.segments.filter((s) => s.tag_ids.length === 0).length ?? 0);

  async function save() {
    if (!draft) return;
    try {
      await api.draftSave($state.snapshot(draft));
      draft = null;
      onDone();
    } catch (e) {
      error = errorText(e);
    }
  }
  async function discard() {
    await api.draftDiscard();
    draft = null;
    onDone();
  }
</script>

<div class="page">
  <h1>Review session</h1>
  {#if draft}
    <p class="muted">Check what you covered. Split or retag parts if you switched without logging it.</p>
    <SessionEditor bind:draft />
    {#if untagged}<p class="warn">{untagged} part{untagged > 1 ? "s are" : " is"} untagged and will show as Untagged in stats.</p>{/if}
    <div class="row">
      <button class="primary" onclick={save}>Save session</button>
      <span class="spacer"></span>
      {#if confirmDiscard}
        <span class="muted">Throw this session away?</span>
        <button class="danger" onclick={discard}>Discard</button>
        <button class="ghost" onclick={() => (confirmDiscard = false)}>Keep</button>
      {:else}
        <button class="ghost" onclick={() => (confirmDiscard = true)}>Discard…</button>
      {/if}
    </div>
    {#if error}<p class="error">{error}</p>{/if}
  {:else}
    <p class="muted">Nothing to review.</p>
  {/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: 14px; max-width: 900px; }
  .warn { color: var(--warn); margin: 0; }
</style>
