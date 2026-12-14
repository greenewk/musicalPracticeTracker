<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { store } from "./lib/store.svelte";
  import Icon from "./components/Icon.svelte";
  import Now from "./screens/Now.svelte";
  import Review from "./screens/Review.svelte";
  import Journal from "./screens/Journal.svelte";
  import Tags from "./screens/Tags.svelte";
  import Stats from "./screens/Stats.svelte";
  import Import from "./screens/Import.svelte";
  import Settings from "./screens/Settings.svelte";

  type Screen = "timer" | "review" | "journal" | "tags" | "stats" | "import" | "settings";
  let screen = $state<Screen>("timer");
  const tabs: [Screen, string, string][] = [
    ["timer", "Practice", "practice"],
    ["journal", "Journal", "journal"],
    ["tags", "Tags", "tags"],
    ["stats", "Stats", "stats"],
  ];
  const lower: [Screen, string, string][] = [
    ["import", "Import", "import"],
    ["settings", "Settings", "settings"],
  ];

  listen<string>("navigate", (e) => (screen = e.payload as Screen));
  const hasDraft = $derived(!!store.timer?.draft);
  const running = $derived(!!store.timer?.active);
  const go = (id: Screen) => (screen = id === "timer" && hasDraft ? "review" : id);
  const isOn = (id: Screen) => screen === id || (id === "timer" && screen === "review");
</script>

<div class="shell">
  <nav>
    <div class="titlebar" data-tauri-drag-region></div>
    {#each tabs as [id, label, icon]}
      <button class:on={isOn(id)} onclick={() => go(id)}>
        <Icon name={icon} />
        <span>{label}</span>
        <span class="spacer"></span>
        {#if id === "timer" && hasDraft}<span class="badge">Review</span>
        {:else if id === "timer" && running}<span class="live" title="Timer running"></span>{/if}
      </button>
    {/each}
    <span class="spacer"></span>
    {#each lower as [id, label, icon]}
      <button class:on={isOn(id)} onclick={() => go(id)}><Icon name={icon} /><span>{label}</span></button>
    {/each}
  </nav>
  <main>
    <div class="drag" data-tauri-drag-region></div>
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
  nav { width: 200px; flex-shrink: 0; padding: 0 10px 14px; display: flex; flex-direction: column; gap: 1px; background: var(--sidebar); border-right: 1px solid #000; }
  :global(html.mac) nav { background: transparent; border-right-color: rgba(0, 0, 0, 0.5); }
  .titlebar { height: 44px; flex-shrink: 0; }
  :global(html:not(.mac)) .titlebar { height: 14px; }
  nav button { justify-content: flex-start; gap: 9px; height: 30px; border: 0; background: transparent; color: var(--muted); padding: 0 10px; font-size: 13.5px; }
  nav button:hover:not(:disabled) { background: rgba(255, 255, 255, 0.05); color: var(--text); }
  nav button.on { background: rgba(255, 255, 255, 0.09); color: var(--text); }
  nav button :global(svg) { opacity: 0.85; }
  .badge { font-size: 11px; font-weight: 650; color: var(--accent-ink); background: var(--accent); border-radius: 999px; padding: 0 7px; line-height: 17px; }
  .live { width: 7px; height: 7px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 3px rgba(63, 191, 134, 0.18); }
  main { flex: 1; overflow-y: auto; padding: 0 36px 40px; background: var(--bg); position: relative; }
  .drag { height: 34px; position: sticky; top: 0; z-index: 5; margin: 0 -36px; }
  :global(html:not(.mac)) .drag { height: 22px; }
</style>
