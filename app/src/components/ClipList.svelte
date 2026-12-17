<script lang="ts">
  import { api, errorText, type ClipView } from "../lib/api";
  import { timeOfDay } from "../lib/format";

  let { clips, showDate = false, showTags = false }: { clips: ClipView[]; showDate?: boolean; showTags?: boolean } = $props();
  let error = $state("");

  const length = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  const day = (iso: string) => new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });

  async function open(id: string, reveal = false) {
    try {
      error = "";
      await api.clipOpen(id, reveal);
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<ul class="clips">
  {#each clips as c (c.id)}
    <li>
      <button class="play" title="Play" aria-label="Play clip" onclick={() => open(c.id)}>
        <svg width="10" height="12" viewBox="0 0 10 12" aria-hidden="true"><path d="M1 1l8 5-8 5z" fill="currentColor" /></svg>
      </button>
      <span class="tnum">{showDate ? `${day(c.started_at)}, ` : ""}{timeOfDay(c.started_at)}</span>
      <span class="faint tnum">{length(c.duration_seconds)}</span>
      {#if showTags && c.tags.length}<span class="faint names">{c.tags.map((t) => t.name).join(" + ")}</span>{/if}
      <button class="ghost reveal small" onclick={() => open(c.id, true)}>Show in Finder</button>
    </li>
  {/each}
</ul>
{#if error}<p class="error small">{error}</p>{/if}

<style>
  .clips { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  li { display: flex; align-items: center; gap: 8px; font-size: 13px; min-height: 26px; }
  .play { width: 24px; height: 24px; padding: 0; border-radius: 50%; color: var(--text); }
  .names { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .reveal { margin-left: auto; height: 24px; padding: 0 8px; opacity: 0; }
  li:hover .reveal, .reveal:focus-visible { opacity: 1; }
</style>
