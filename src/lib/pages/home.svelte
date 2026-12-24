<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { Mic, Zap, FileAudio, Copy } from "lucide-svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { nav } from "../pages.svelte.js";

  let state = $state("");
  let model = $state("");
  let hotkey = $state("");
  let lastText = $state("");
  let busy = $state(false);
  let paused = $state(false);
  let installed = $state<{ id: string; name: string }[]>([]);
  // Le modèle choisi est-il téléchargé ? (1er lancement : non)
  let ready = $state(true);
  const checkReady = () =>
    invoke<{ ready: boolean }>("model_ready").then((r) => (ready = r.ready));
  let fileBusy = $state(false);
  let fileResult = $state("");
  let fileError = $state("");
  let fileName = $state("");

  const stateInfo: Record<string, string> = {
    Idle: "Prêt",
    Recording: "Écoute…",
    Transcribing: "Transcription…",
    Paused: "En pause",
    Error: "Erreur",
  };
  const label = $derived(stateInfo[state] ?? (state || "…"));

  onMount(async () => {
    const s = await invoke<{ hotkey: string; model_name: string }>("get_settings");
    hotkey = s.hotkey;
    model = s.model_name;
    state = await invoke<string>("get_state");
    const cat = await invoke<{ id: string; installed: boolean }[]>("catalog_state");
    installed = cat.filter((m) => m.installed).map((m) => ({ id: m.id, name: m.id }));
    checkReady();
    await listen<string>("state-changed", (e) => {
      state = e.payload;
      paused = e.payload === "Paused";
      if (e.payload === "Idle" || e.payload === "Error") busy = false;
    });
    await listen<string>("transcription-done", (e) => {
      lastText = e.payload;
      busy = false;
    });
    await listen<string>("error", () => (busy = false));
    await listen<string>("model-status", (e) => {
      model = e.payload;
      checkReady();
    });
    await listen<{ path: string; text?: string; error?: string }>(
      "file-transcription-done",
      (e) => {
        fileBusy = false;
        if (e.payload.error) {
          fileError = e.payload.error;
        } else {
          fileResult = e.payload.text || "";
          fileError = "";
          fileName = e.payload.path.split("\\").pop() || e.payload.path;
        }
      },
    );
    await getCurrentWindow().onDragDropEvent((ev) => {
      if (ev.payload.type === "drop" && ev.payload.paths.length > 0) {
        transcrireFichier(ev.payload.paths[0]);
      }
    });
  });

  async function transcrireFichier(path?: string) {
    if (fileBusy) return;
    fileError = "";
    if (!path) {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Audio", extensions: ["wav", "mp3", "m4a", "ogg", "flac", "aac", "opus"] }],
      });
      if (!picked) return;
      path = picked as string;
    }
    fileBusy = true;
    fileResult = "";
    fileName = (path as string).split("\\").pop() || path;
    await invoke("transcribe_file", { path });
  }

  async function copierFichier() {
    await invoke("copy_text", { text: fileResult });
    fileError = "";
  }

  async function changerModele(id: string) {
    if (!id || id === model) return;
    busy = true;
    try {
      await invoke("set_model", { id });
      model = id;
    } catch (e) {
      console.error(e);
    }
    busy = false;
  }

  async function toggle() {
    busy = true;
    try {
      if (state === "Recording") await invoke("stop_recording");
      else await invoke("start_recording");
    } catch {
      busy = false;
    }
  }

  async function togglePause() {
    try {
      if (paused) await invoke("resume_system");
      else await invoke("pause_system");
    } catch (e) {
      console.error(e);
    }
  }
</script>

{#if !ready}
  <div class="notice" role="status">
    <div class="grow">
      <strong>{installed.length === 0 ? "Aucun modèle téléchargé" : "Le modèle choisi n'est pas téléchargé"}</strong>
      <span>Télécharge un modèle de transcription pour pouvoir t'en servir.</span>
    </div>
    <button class="btn primary" onclick={() => (nav.current = "models")}>Choisir un modèle</button>
  </div>
{/if}

<div class="status">
  <div class="stat">
    <span class="dot" class:ok={state === "Idle"} class:rec={state === "Recording"}
      class:busy={state === "Transcribing"} class:paused={paused}></span>
    <div class="grow">
      <div class="statlabel">{label}</div>
      <div class="model num">{model}</div>
    </div>
    {#if paused}
      <span class="pausetag">Système suspendu : les raccourcis sont désactivés</span>
    {/if}
  </div>
  {#if !paused}
    {#if installed.length > 0}
      <div class="chips">
        {#each installed as m}
          <button
            class="chip"
            class:sel={model === m.id}
            disabled={busy}
            onclick={() => changerModele(m.id)}
          >
            {m.id.replace("ggml-", "").replace(".bin", "")}
          </button>
        {/each}
      </div>
    {/if}
    <button class="btn primary cta" onclick={toggle} disabled={busy}>
      {state === "Recording" ? "Arrêter" : "Démarrer la transcription"}
    </button>
    <p class="hint">
      Partout dans Windows, appuie sur <span class="kbd">{hotkey}</span> : le texte s'écrit
      dans l'app au focus.
    </p>
  {:else}
    <button class="btn cta" onclick={togglePause}>Réactiver le système</button>
  {/if}
</div>

{#if fileResult || fileError}
<div class="card">
  <h2>Fichier : {fileName}</h2>
  {#if fileError}
    <p class="ferr">{fileError}</p>
  {:else}
    <p class="last">{fileResult}</p>
    <button class="btn" onclick={copierFichier} style="margin-top:10px">
      <Copy size={14} strokeWidth={1.7} style="margin-right:6px; vertical-align:-2px" />
      Copier
    </button>
  {/if}
</div>
{/if}

<div class="card">
  <h2>Dernière transcription</h2>
  <p class="last" class:empty={!lastText}>
    {lastText || "Rien pour l'instant."}
  </p>
</div>

<style>
  .status {
    background: var(--layer);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .stat { display: flex; align-items: center; gap: 10px; }
  .dot { width: 9px; height: 9px; border-radius: 50%; background: var(--text-3); }
  .dot.ok { background: var(--ok); }
  .dot.rec { background: var(--err); animation: pulse 1.2s ease-in-out infinite; }
  .dot.busy { background: var(--warn); animation: pulse 1.2s ease-in-out infinite; }
  .dot.paused { background: var(--warn); }
  .statlabel { font-size: 14px; font-weight: 600; }
  .model { font-size: 12px; color: var(--text-3); font-family: "Cascadia Mono", ui-monospace, monospace; }
  .pausetag { font-size: 12px; color: var(--warn); }
  .cta { height: 36px; font-size: 14px; font-weight: 600; }
  .hint { margin: 0; font-size: 12px; color: var(--text-3); text-align: center; }
  .chips { display: flex; gap: 6px; flex-wrap: wrap; justify-content: center; }
  .chip {
    padding: 5px 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--layer);
    color: var(--text-2);
    font-family: inherit;
    font-size: 12px;
    cursor: pointer;
    transition: background 80ms ease;
  }
  .chip:hover:not(:disabled) { background: var(--layer-hover); color: var(--text); }
  .chip.sel {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }
  .last { margin: 0; font-size: 13px; line-height: 1.5; }
  .last.empty { color: var(--text-3); font-style: italic; }
  .file-row { display: flex; align-items: center; gap: 10px; justify-content: center; }
  .drophint { font-size: 11px; color: var(--text-3); }
  .ferr { color: var(--err); font-size: 13px; margin: 0; }
  @keyframes pulse { 50% { opacity: .35; } }
  .notice {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    border: 1px solid var(--accent);
    border-radius: var(--r-lg);
    background: var(--accent-soft);
    font-size: 12px;
    color: var(--text-2);
  }
  .notice .grow { flex: 1; display: flex; flex-direction: column; gap: 2px; }
  .notice strong { color: var(--text); font-size: 13px; }
</style>
