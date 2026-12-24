<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import FluentSelect from "../FluentSelect.svelte";

  type Settings = {
    audio_device: string; record_mode: string; silence_duration_ms: number;
    vad_threshold: number; [k: string]: unknown;
  };

  let settings = $state<Settings | null>(null);
  let devices = $state<string[]>([]);
  let level = $state(0);
  let probing = $state(false);
  let saved = $state(false);

  async function save(patch: Partial<Settings>) {
    if (!settings) return;
    settings = { ...settings, ...patch };
    await invoke("save_settings", { settings });
    saved = true;
    setTimeout(() => (saved = false), 1500);
  }

  async function toggleProbe() {
    if (probing) {
      await invoke("stop_level_probe");
      probing = false;
    } else {
      await invoke("start_level_probe");
      probing = true;
    }
  }

  onMount(async () => {
    settings = await invoke<Settings>("get_settings");
    devices = await invoke<string[]>("list_audio_devices");
    const un = listen<number>("audio-level", (e) => (level = e.payload));
    return () => {
      un.then((f) => f());
      invoke("stop_level_probe");
    };
  });
</script>

{#if settings}
  <div class="card">
    <div class="row">
      <div>
        <div class="label">Micro</div>
        <div class="desc">Périphérique d'entrée utilisé pour la transcription.</div>
      </div>
      <FluentSelect
        value={settings.audio_device}
        options={[{ value: "", label: "Défaut système" }, ...devices.map((d) => ({ value: d, label: d }))]}
        width="220px"
        onchange={(v) => save({ audio_device: v })}
      />
    </div>
  </div>

  <div class="card">
    <h2>Mode d'enregistrement</h2>
    <div class="modes">
      {#each [
        { id: "vad", name: "Auto", desc: "S'arrête tout seul au silence" },
        { id: "manual", name: "Manuel", desc: "1er appui démarre, 2e arrête" },
        { id: "pushtotalk", name: "Push-to-talk", desc: "Maintenir la touche pour parler" },
      ] as m}
        <button
          class="mode"
          class:sel={settings.record_mode === m.id}
          onclick={() => save({ record_mode: m.id })}
        >
          <strong>{m.name}</strong>
          <span>{m.desc}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="card">
    <div class="row">
      <div>
        <div class="label">Silence avant arrêt</div>
        <div class="desc">{(settings.silence_duration_ms / 1000).toFixed(1)} s — mode Auto seulement.</div>
      </div>
      <input
        type="range" min="500" max="5000" step="100"
        value={settings.silence_duration_ms}
        onchange={(e) => save({ silence_duration_ms: +e.currentTarget.value })}
      />
    </div>
    <div class="row" style="margin-top: 14px">
      <div>
        <div class="label">Sensibilité</div>
        <div class="desc">Vers la droite : détecte une voix plus faible. Mode Auto seulement.</div>
      </div>
      <!-- Curseur inversé par rapport au seuil stocké : droite = seuil bas =
           plus sensible. Seuil = (55 - position) / 1000, plage 0,005–0,05. -->
      <input
        type="range" min="5" max="50" step="1"
        value={55 - Math.round(settings.vad_threshold * 1000)}
        onchange={(e) => save({ vad_threshold: (55 - +e.currentTarget.value) / 1000 })}
      />
    </div>
  </div>

  <div class="card">
    <h2>Test du micro</h2>
    <div class="row">
      <div class="desc">Parle et vérifie que le niveau bouge.</div>
      <button aria-label="Test du micro" class="btn" class:primary={!probing} class:danger={probing} onclick={toggleProbe}>
        {probing ? "Arrêter le test" : "Tester"}
      </button>
    </div>
    <div class="meter"><div class="fill" style="width: {Math.min(100, level * 600)}%"></div></div>
  </div>

  {#if saved}
    <div class="saved">Réglages enregistrés ✓</div>
  {/if}
{/if}

<style>
  select { min-width: 220px; }
  .modes { display: flex; gap: 10px; }
  .mode {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--layer);
    color: var(--text-2);
    cursor: pointer;
    text-align: left;
    font-size: 12px;
  }
  .mode strong { color: var(--text); font-size: 13px; }
  .mode.sel { border-color: var(--accent); background: rgba(76, 125, 255, 0.1); }
  input[type="range"] { width: 180px; }
  .meter {
    margin-top: 14px;
    height: 8px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.06);
    overflow: hidden;
  }
  .fill { height: 100%; background: var(--accent); transition: width 60ms linear; }
  .saved {
    text-align: center; font-size: 12px; color: var(--ok);
  }
</style>
