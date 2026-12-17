<script lang="ts">
  // Add a session after the fact, for when the timer wasn't running. Starts as
  // one 30-minute part that ended now; the date, start time, length and tags
  // are all editable, and the session can be edited later in the Journal.
  import { api, errorText, type Draft, type Instrument } from "../lib/api";
  import { localIso, minutes } from "../lib/format";
  import SessionEditor from "./SessionEditor.svelte";

  let { instrument, tagIds = [], onclose }: {
    instrument: Instrument;
    tagIds?: string[];
    onclose: (savedSeconds: number | null) => void;
  } = $props();

  const end = new Date();
  const start = new Date(end.getTime() - 30 * 60000);
  // svelte-ignore state_referenced_locally
  let draft = $state<Draft>({
    instrument,
    notes: null,
    segments: [{ tag_ids: [...tagIds], started_at: localIso(start), ended_at: localIso(end), duration_seconds: 1800, metronome_used: false, bpm: null, notes: null }],
  });
  let error = $state("");
  let saving = $state(false);

  async function save() {
    if (!draft.segments.length) {
      error = "Add at least one part.";
      return;
    }
    saving = true;
    try {
      error = "";
      await api.sessionAdd($state.snapshot(draft));
      onclose(draft.segments.reduce((n, g) => n + g.duration_seconds, 0));
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<section class="panel add">
  <div class="row">
    <h2>Add a past session</h2>
    <span class="spacer"></span>
    <span class="faint small">Set when you started, how long, and what you played.</span>
  </div>
  <SessionEditor bind:draft editableStart editableInstrument />
  {#if error}<p class="error">{error}</p>{/if}
  <div class="row">
    <button class="primary" disabled={saving} onclick={save}>Save session</button>
    <button class="ghost" onclick={() => onclose(null)}>Cancel</button>
  </div>
</section>

<style>
  .add { display: flex; flex-direction: column; gap: 14px; }
</style>
