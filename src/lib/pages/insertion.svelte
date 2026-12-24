<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  type Settings = {
    insertion_mode: string; insert_delay_ms: number; restore_clipboard: boolean;
    [k: string]: unknown;
  };
  let settings = $state<Settings | null>(null);
  let saved = $state(false);

  async function save(patch: Partial<Settings>) {
    if (!settings) return;
    settings = { ...settings, ...patch };
    await invoke("save_settings", { settings });
    saved = true;
    setTimeout(() => (saved = false), 1500);
  }

  onMount(async () => {
    settings = await invoke<Settings>("get_settings");
  });
</script>

{#if settings}
  <div class="card">
    <h2>Comment le texte est inséré</h2>
    <div class="modes">
      {#each [
        { id: "direct", name: "Saisie directe", desc: "Le texte est tapé lettre par lettre dans l'app au focus. Le presse-papier n'est jamais touché." },
        { id: "clipboardpaste", name: "Presse-papier + collage", desc: "Copie puis colle instantanément (Ctrl+V simulé). Idéal pour les textes très longs." },
        { id: "clipboardonly", name: "Copie seulement", desc: "Le texte va au presse-papier ; tu le colles où tu veux, quand tu veux." },
      ] as m}
        <button
          class="mode"
          class:sel={settings.insertion_mode === m.id}
          onclick={() => save({ insertion_mode: m.id })}
        >
          <strong>{m.name}</strong>
          <span>{m.desc}</span>
        </button>
      {/each}
    </div>
  </div>

  {#if settings.insertion_mode === "clipboardpaste"}
    <div class="card">
      <div class="row">
        <div>
          <div class="label">Restaurer le presse-papier</div>
          <div class="desc">Remet ton ancien contenu après le collage automatique.</div>
        </div>
        <button
          aria-label="Restaurer le presse-papier"
          class="toggle"
          class:on={settings.restore_clipboard}
          onclick={() => save({ restore_clipboard: !settings!.restore_clipboard })}
        ></button>
      </div>
    </div>
  {/if}

  <div class="card">
    <div class="row">
      <div>
        <div class="label">Délai avant insertion</div>
        <div class="desc">
          {settings.insert_delay_ms} ms : laisse l'app cible reprendre le focus
          après l'overlay. Augmente si des collages sont « avalés ».
        </div>
      </div>
      <input
        type="range" min="0" max="500" step="20"
        value={settings.insert_delay_ms}
        onchange={(e) => save({ insert_delay_ms: +e.currentTarget.value })}
      />
    </div>
  </div>

  {#if saved}
    <div class="saved">Réglages enregistrés ✓</div>
  {/if}
{/if}

<style>
  .modes { display: flex; flex-direction: column; gap: 10px; }
  .mode {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--layer);
    color: var(--text-2);
    cursor: pointer;
    text-align: left;
    font-size: 12px;
    line-height: 1.5;
  }
  .mode strong { color: var(--text); font-size: 14px; }
  .mode.sel { border-color: var(--accent); background: rgba(76, 125, 255, 0.1); }
  input[type="range"] { width: 180px; }
  .saved { text-align: center; font-size: 12px; color: var(--ok); }
</style>
