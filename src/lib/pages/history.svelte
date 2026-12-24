<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  type Entry = { id: number; text: string; created_at: string; duration_ms: number; model: string };

  let entries = $state<Entry[]>([]);
  let query = $state("");
  let busy = $state(false);
  let note = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function load() {
    entries = await invoke<Entry[]>("history_list", { query, limit: 300 });
  }

  function debounced() {
    clearTimeout(timer);
    timer = setTimeout(load, 250);
  }

  onMount(() => {
    load();
    return () => clearTimeout(timer);
  });

  async function reinsert(e: Entry) {
    busy = true;
    note = "";
    try {
      await invoke("history_reinsert", { id: e.id });
      note = "Réinséré dans l'app au focus ✓";
    } catch (err) {
      note = String(err);
    }
    busy = false;
    setTimeout(() => (note = ""), 2500);
  }

  async function copier(e: Entry) {
    await invoke("history_copy", { id: e.id });
    note = "Copié dans le presse-papier ✓";
    setTimeout(() => (note = ""), 2000);
  }

  async function supprimer(e: Entry) {
    await invoke("history_delete", { id: e.id });
    await load();
  }

  async function toutEffacer() {
    if (!confirm("Effacer tout l'historique ? Action irréversible.")) return;
    await invoke("history_clear");
    await load();
  }
</script>

<div class="card">
  <div class="row">
    <input
      type="text"
      placeholder="Rechercher (sans accents : ca trouve ça)…"
      bind:value={query}
      oninput={debounced}
      class="search"
    />
    <button class="btn danger" onclick={toutEffacer}>Tout effacer</button>
  </div>
</div>

{#if note}
  <div class="note">{note}</div>
{/if}

{#if entries.length === 0}
  <div class="card empty">Aucune transcription {query ? "ne correspond" : "pour l'instant"}.</div>
{:else}
  {#each entries as e}
    <div class="card entry">
      <div class="meta">
        <span>{e.created_at}</span>
        <span>{(e.duration_ms / 1000).toFixed(1)} s</span>
        <span>{e.model.replace("ggml-", "").replace(".bin", "")}</span>
      </div>
      <p class="text">{e.text}</p>
      <div class="actions">
        <button class="btn primary" onclick={() => reinsert(e)} disabled={busy}>
          Réinsérer
        </button>
        <button class="btn" onclick={() => copier(e)}>Copier</button>
        <button class="btn danger" onclick={() => supprimer(e)}>Supprimer</button>
      </div>
    </div>
  {/each}
{/if}

<style>
  .search { flex: 1; }
  .note {
    text-align: center;
    font-size: 13px;
    color: var(--ok);
    background: rgba(63, 185, 111, 0.08);
    border: 1px solid rgba(63, 185, 111, 0.25);
    border-radius: var(--r);
    padding: 8px;
  }
  .empty { color: var(--text-3); font-style: italic; text-align: center; }
  .entry .meta {
    display: flex;
    gap: 12px;
    font-size: 11px;
    color: var(--text-3);
    margin-bottom: 8px;
  }
  .entry .text { margin: 0 0 12px; font-size: 14px; line-height: 1.55; }
  .entry .actions { display: flex; gap: 8px; }
</style>
