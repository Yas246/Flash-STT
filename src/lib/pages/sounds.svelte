<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  type Settings = { sounds_enabled: boolean; sound_volume: number; [k: string]: unknown };
  let settings = $state<Settings | null>(null);
  let saved = $state(false);

  async function save(patch: Partial<Settings>) {
    if (!settings) return;
    settings = { ...settings, ...patch };
    await invoke("save_settings", { settings });
    saved = true;
    setTimeout(() => (saved = false), 1500);
  }

  function ecouter(kind: string) {
    invoke("play_sound", { kind });
  }

  onMount(async () => {
    settings = await invoke<Settings>("get_settings");
  });
</script>

{#if settings}
  <div class="card">
    <div class="row">
      <div>
        <div class="label">Sons de feedback</div>
        <div class="desc">Bips courts à chaque étape de la transcription — aucun fichier, tout est synthétisé.</div>
      </div>
      <button
        aria-label="Activer les sons"
        class="toggle"
        class:on={settings.sounds_enabled}
        onclick={() => save({ sounds_enabled: !settings!.sounds_enabled })}
      ></button>
    </div>
    <div class="row" style="margin-top: 16px">
      <div>
        <div class="label">Volume</div>
        <div class="desc">{settings.sound_volume} %</div>
      </div>
      <input
        type="range" min="0" max="100" step="5"
        value={settings.sound_volume}
        onchange={(e) => save({ sound_volume: +e.currentTarget.value })}
      />
    </div>
  </div>

  <div class="card">
    <h2>Écouter</h2>
    <div class="tests">
      <button class="btn" onclick={() => ecouter("start")}>Démarrage</button>
      <button class="btn" onclick={() => ecouter("stop")}>Arrêt</button>
      <button class="btn" onclick={() => ecouter("done")}>Transcription prête</button>
      <button class="btn" onclick={() => ecouter("reject")}>Rejet</button>
      <button class="btn" onclick={() => ecouter("pause")}>Suspension</button>
      <button class="btn" onclick={() => ecouter("resume")}>Réactivation</button>
    </div>
  </div>

  {#if saved}
    <div class="saved">Réglages enregistrés ✓</div>
  {/if}
{/if}

<style>
  input[type="range"] { width: 180px; }
  .tests { display: flex; gap: 10px; flex-wrap: wrap; }
  .saved { text-align: center; font-size: 12px; color: var(--ok); }
</style>
