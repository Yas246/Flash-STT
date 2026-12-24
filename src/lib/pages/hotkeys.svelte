<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";

  type Settings = { hotkey: string; hotkey_pause: string; hotkey_session: string; record_mode: string; [k: string]: unknown };
  let settings = $state<Settings | null>(null);
  let capturing = $state<null | "record" | "pause" | "session">(null);
  let draft = $state("");
  let saved = $state(false);

  function keyName(e: KeyboardEvent): string | null {
    const k = e.key;
    if (k === "Escape") return null; // annule
    const map: Record<string, string> = {
      " ": "space", Enter: "enter", Tab: "tab", Backspace: "backspace",
      ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
    };
    if (map[k]) return map[k];
    if (/^[a-zA-Z0-9]$/.test(k)) return k.toLowerCase();
    if (/^F[1-9]$|^F1[0-9]$|^F2[0-4]$/.test(k)) return k.toLowerCase();
    if (/^[,.\;\/']$/.test(k)) return k;
    return null;
  }

  function onKey(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    const name = keyName(e);
    if (name === null && e.key === "Escape") {
      capturing = null;
      draft = "";
      return;
    }
    if (name === null) return;
    const mods: string[] = [];
    if (e.ctrlKey) mods.push("ctrl");
    if (e.shiftKey) mods.push("shift");
    if (e.altKey) mods.push("alt");
    if (e.metaKey) mods.push("super");
    draft = [...mods, name].join("+");
    capturing = null;
    window.removeEventListener("keydown", onKey, true);
  }

  async function valider() {
    if (!settings || !draft || !capturingTarget) return;
    const field =
      capturingTarget === "pause" ? "hotkey_pause"
      : capturingTarget === "session" ? "hotkey_session"
      : "hotkey";
    settings = { ...settings, [field]: draft };
    try {
      await invoke("save_settings", { settings });
      saved = true;
      setTimeout(() => (saved = false), 1500);
    } catch (e) {
      alert("Raccourci refusé : " + String(e));
    }
    draft = "";
    capturingTarget = "";
  }

  let capturingTarget = $state("");

  function commencer(target: "record" | "pause" | "session") {
    draft = "";
    capturingTarget = target;
    capturing = target;
    window.addEventListener("keydown", onKey, true);
  }

  onMount(() => {
    invoke<Settings>("get_settings").then((s) => (settings = s));
    return () => window.removeEventListener("keydown", onKey, true);
  });
</script>

{#if settings}
  <div class="card">
    <div class="row">
      <div>
        <div class="label">Raccourci de transcription</div>
        <div class="desc">
          {#if settings.record_mode === "pushtotalk"}
            Mode push-to-talk : <strong>maintiens</strong> cette touche pour parler.
          {:else}
            Presse-la n'importe où pour démarrer {settings.record_mode === "manual" ? "et re-presse-la pour arrêter" : "(arrêt auto au silence)"}.
          {/if}
        </div>
      </div>
      <div class="capture-zone">
        {#if capturing === "record"}
          <span class="capturing">Appuie sur la combinaison… (Échap pour annuler)</span>
        {:else if draft && capturingTarget === "record"}
          <span class="kbd">{draft}</span>
          <button class="btn primary" onclick={valider}>Valider</button>
          <button class="btn" onclick={() => (draft = "")}>Annuler</button>
        {:else}
          <span class="kbd">{settings.hotkey}</span>
          <button class="btn" onclick={() => commencer("record")}>Changer</button>
        {/if}
      </div>
    </div>
  </div>

  <div class="card">
    <div class="row">
      <div>
        <div class="label">Suspendre / réactiver le système</div>
        <div class="desc">Décharge le modèle de la mémoire et désactive les raccourcis. La transcription ne peut plus démarrer tant que le système est suspendu.</div>
      </div>
      <div class="capture-zone">
        {#if capturing === "pause"}
          <span class="capturing">Appuie sur la combinaison… (Échap pour annuler)</span>
        {:else if draft && capturingTarget === "pause"}
          <span class="kbd">{draft}</span>
          <button class="btn primary" onclick={valider}>Valider</button>
          <button class="btn" onclick={() => { draft = ""; capturingTarget = ""; }}>Annuler</button>
        {:else}
          <span class="kbd">{settings.hotkey_pause}</span>
          <button class="btn" onclick={() => commencer("pause")}>Changer</button>
        {/if}
      </div>
    </div>
  </div>

  <div class="card">
    <div class="row">
      <div>
        <div class="label">Session (son du PC)</div>
        <div class="desc">Démarre ou arrête une session : transcription longue du son du PC, affichée dans l'onglet Sessions. Rien n'est tapé dans l'app au focus.</div>
      </div>
      <div class="capture-zone">
        {#if capturing === "session"}
          <span class="capturing">Appuie sur la combinaison… (Échap pour annuler)</span>
        {:else if draft && capturingTarget === "session"}
          <span class="kbd">{draft}</span>
          <button class="btn primary" onclick={valider}>Valider</button>
          <button class="btn" onclick={() => { draft = ""; capturingTarget = ""; }}>Annuler</button>
        {:else}
          <span class="kbd">{settings.hotkey_session}</span>
          <button class="btn" onclick={() => commencer("session")}>Changer</button>
        {/if}
      </div>
    </div>
  </div>

  <div class="card">
    <div class="row">
      <div>
        <div class="label">Annuler la transcription en cours</div>
        <div class="desc">Pendant l'écoute, appuie sur <strong>Échap</strong> pour jeter l'enregistrement sans transcrire ni insérer. La touche n'est captée que pendant l'enregistrement.</div>
      </div>
      <div class="capture-zone"><span class="kbd">Échap</span></div>
    </div>
  </div>

  <div class="card">
    <h2>À savoir</h2>
    <p class="desc">
      La capture ne peut pas utiliser les touches déjà réservées par Windows ou
      par d'autres applications : si l'app ne réagit plus après un changement,
      reviens sur <span class="kbd">ctrl+shift+d</span>.
    </p>
  </div>

  {#if saved}
    <div class="saved">Raccourci actif ✓</div>
  {/if}
{/if}

<style>
  .capture-zone { display: flex; align-items: center; gap: 10px; }
  .capturing { font-size: 13px; color: var(--accent); animation: pulse 1.2s ease-in-out infinite; }
  .desc strong { color: var(--text); }
  .saved { text-align: center; font-size: 12px; color: var(--ok); }
  @keyframes pulse { 50% { opacity: .35; } }
</style>
