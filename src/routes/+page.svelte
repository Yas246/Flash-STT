<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Overlay from "$lib/Overlay.svelte";
  import Settings from "$lib/Settings.svelte";

  // Chaque fenêtre Tauri charge la même SPA ; on route sur le label.
  const label = getCurrentWindow().label;
</script>

{#if label === "overlay"}
  <Overlay />
{:else}
  <Settings />
{/if}
