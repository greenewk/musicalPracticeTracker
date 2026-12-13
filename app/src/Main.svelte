<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { store } from "./lib/store.svelte";
  import Now from "./screens/Now.svelte";
  import Review from "./screens/Review.svelte";
  import Journal from "./screens/Journal.svelte";
  import Tags from "./screens/Tags.svelte";
  import Stats from "./screens/Stats.svelte";
  import Import from "./screens/Import.svelte";
  import Settings from "./screens/Settings.svelte";

  type Screen = "timer" | "review" | "journal" | "tags" | "stats" | "import" | "settings";
  let screen = $state<Screen>("timer");
  const tabs: [Screen, string][] = [
    ["timer", "Practice"],
    ["journal", "Journal"],
    ["tags", "Tags"],
    ["stats", "Stats"],
    ["import", "Import"],
    ["settings", "Settings"],
  ];

  listen<string>("navigate", (e) => (screen = e.payload as Screen));
  const hasDraft = $derived(!!store.timer?.draft);
</script>

<div class="shell">
  <nav>
    <div class="brand">Practice Tracker</div>
    {#each tabs as [id, label]}
      <button class:on={screen === id || (id === "timer" && screen === "review")} onclick={() => (screen = id === "timer" && hasDraft ? "review" : id)}>
        {label}
        {#if id === "timer" && hasDraft}<span class="badge">review</span>{/if}
      </button>
    {/each}
  </nav>
  <main>
    {#if screen === "timer"}<Now onReview={() => (screen = "review")} />
    {:else if screen === "review"}<Review onDone={() => (screen = "journal")} />
    {:else if screen === "journal"}<Journal />
    {:else if screen === "tags"}<Tags />
    {:else if screen === "stats"}<Stats />
    {:else if screen === "import"}<Import />
    {:else}<Settings />{/if}
  </main>
</div>

<style>
  .shell { display: flex; height: 100vh; }
  nav { width: 190px; padding: 18px 10px; border-right: 1px solid var(--line); display: flex; flex-direction: column; gap: 2px; background: #151518; }
  .brand { font-weight: 700; padding: 0 10px 14px; }
  nav button { text-align: left; border: 0; background: transparent; color: var(--muted); padding: 8px 10px; display: flex; justify-content: space-between; }
  nav button.on { background: var(--panel-2); color: var(--text); }
  .badge { font-size: 11px; color: var(--accent-ink); background: var(--accent); border-radius: 999px; padding: 0 7px; }
  main { flex: 1; overflow-y: auto; padding: 22px 26px; }
</style>
