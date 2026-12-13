<script lang="ts">
  import Main from "./Main.svelte";
  import Switcher from "./Switcher.svelte";
  import { startStore } from "./lib/store.svelte";

  const isSwitcher = location.hash.startsWith("#/switcher");
  startStore();
</script>

{#if isSwitcher}
  <Switcher />
{:else}
  <Main />
{/if}
