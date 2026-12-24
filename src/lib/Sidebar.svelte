<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { nav, PAGES } from "./pages.svelte.js";
  import {
    Home, Database, Keyboard, Mic, TextCursorInput, Volume2, History, Settings, Radio,
  } from "lucide-svelte";

  const icons: Record<string, any> = {
    Home, Database, Keyboard, Mic, TextCursorInput, Volume2, History, Settings, Radio,
  };

  // Version réelle de l'app (tauri.conf.json), jamais écrite en dur.
  let version = $state("");
  getVersion().then((v) => (version = v));
</script>

<nav class="sidebar">
  {#each PAGES as p}
    <button
      class="item"
      class:active={nav.current === p.id}
      onclick={() => (nav.current = p.id)}
    >
      <svelte:component this={icons[p.icon]} size={17} strokeWidth={1.6} />
      <span>{p.label}</span>
    </button>
  {/each}
  <div class="spacer"></div>
  {#if version}<span class="version num">Version {version}</span>{/if}
</nav>

<style>
  .sidebar {
    width: 196px;
    height: 100vh;
    position: sticky;
    top: 0;
    overflow-y: auto;
    background: var(--sidebar-bg);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 1px;
    /* Pas d'en-tête : le nom et le logo sont dans la barre de titre. */
    padding: 20px 8px 14px;
    box-sizing: border-box;
    flex-shrink: 0;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 11px;
    height: 34px;
    padding: 0 10px;
    border: none;
    border-radius: var(--r);
    background: transparent;
    color: var(--text-2);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    transition: background 80ms ease;
  }
  .item:hover { background: var(--layer-hover); color: var(--text); }
  .item.active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }
  .spacer { flex: 1; }
  .version { font-size: 11px; color: var(--text-3); padding: 0 10px; }
</style>
