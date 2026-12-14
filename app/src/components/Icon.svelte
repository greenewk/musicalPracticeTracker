<script lang="ts">
  // Small monochrome line icons (16px), drawn to match SF Symbols' weight.
  let { name, size = 16 }: { name: string; size?: number } = $props();
  const paths: Record<string, string> = {
    practice: "M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13Z M6.5 5.5v5l4-2.5-4-2.5Z",
    journal: "M3.5 2.5h7.5a1.5 1.5 0 0 1 1.5 1.5v9.5H5a1.5 1.5 0 0 1-1.5-1.5v-9.5Z M3.5 12a1.5 1.5 0 0 1 1.5-1.5h7.5 M6 5.5h4 M6 7.5h3",
    tags: "M2.5 3v4.2a1 1 0 0 0 .3.7l5.8 5.8a1 1 0 0 0 1.4 0l3.7-3.7a1 1 0 0 0 0-1.4L7.9 2.8a1 1 0 0 0-.7-.3H3a.5.5 0 0 0-.5.5Z M5.5 5.5h.01",
    stats: "M2.5 13.5h11 M4.5 11V8 M7.5 11V4 M10.5 11V6.5 M13 11V9.5",
    import: "M8 2.5v7.5 M5 7l3 3 3-3 M2.5 10.5v2a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-2",
    settings: "M8 10.2a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4Z M8 1.5v1.7 M8 12.8v1.7 M1.5 8h1.7 M12.8 8h1.7 M3.4 3.4l1.2 1.2 M11.4 11.4l1.2 1.2 M3.4 12.6l1.2-1.2 M11.4 4.6l1.2-1.2",
  };
</script>

<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name] ?? ""} />
</svg>
