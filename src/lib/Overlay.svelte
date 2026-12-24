<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { invoke } from "@tauri-apps/api/core";

  let state = $state("Idle");
  let level = $state(0);
  let error = $state("");
  let partial = $state("");
  // Mode Session : pastille « ● durée », sans texte (usage en réunion).
  let sessionStart = $state(0);
  // left | center | right : la pastille se colle au bord dans les coins.
  let pillAlign = $state("center");
  // Après l'arrêt : identification des intervenants en cours.
  let diarizing = $state(false);
  // Indicateur de niveau : "bar" (barre) ou "wave" (ondes défilantes).
  let meterStyle = $state("bar");
  // Ondes : une barre toutes les 50 ms (pic du niveau sur l'intervalle),
  // les plus anciennes à gauche. Hors écoute, le niveau retombe à zéro et
  // les ondes s'aplatissent.
  const WAVE_BARS = 28;
  let wave = $state(new Array(WAVE_BARS).fill(0));
  let peak = 0;
  setInterval(() => {
    if (meterStyle !== "wave" || !labels[state]) return;
    const v = state === "Recording" ? peak : 0;
    peak = 0;
    wave = [...wave.slice(1), v];
  }, 50);
  // RMS → hauteur 0..1 : racine pour que la voix normale (RMS ~0,02-0,1)
  // remplisse la hauteur sans que le bruit de fond ne dépasse un point.
  const waveHeight = (v: number) => Math.min(1, Math.sqrt(v * 8));
  const ACCENTS: Record<string, { dark: string; light: string }> = {
    blue: { dark: "#60cdff", light: "#0067c0" },
    purple: { dark: "#b596ff", light: "#7141c8" },
    green: { dark: "#6ccb5f", light: "#0f7b0f" },
    orange: { dark: "#fcc66d", light: "#9d5d00" },
    pink: { dark: "#ff99c8", light: "#c9367f" },
  };
  type Appearance = { theme: string; accent: string; meter_style?: string };
  // Thème, couleur d'accent et style d'indicateur. L'overlay est créé une
  // seule fois au démarrage : on relit ces réglages à chaque début de dictée,
  // sinon un changement fait dans Paramètres n'y apparaîtrait qu'après un
  // redémarrage de l'app.
  function applyAppearance(s: Appearance) {
    meterStyle = s.meter_style ?? "bar";
    const root = document.documentElement;
    root.dataset.theme = s.theme;
    const eff =
      s.theme === "light" || s.theme === "dark"
        ? s.theme
        : window.matchMedia("(prefers-color-scheme: light)").matches
          ? "light"
          : "dark";
    const c = (ACCENTS[s.accent] ?? ACCENTS.blue)[eff];
    root.style.setProperty("--accent", c);
    root.style.setProperty("--accent-soft", eff === "dark" ? c + "1f" : c + "1a");
  }
  const loadAppearance = () => invoke<Appearance>("get_settings").then(applyAppearance);
  let now = $state(Date.now());
  const elapsed = $derived.by(() => {
    const s = Math.max(0, Math.floor((now - sessionStart) / 1000));
    const h = Math.floor(s / 3600);
    const mm = String(Math.floor((s % 3600) / 60)).padStart(h ? 2 : 1, "0");
    const ss = String(s % 60).padStart(2, "0");
    return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
  });
  setInterval(() => (now = Date.now()), 1000);

  const scrollEnd = () => setTimeout(() => {
    const el = document.querySelector(".partial");
    if (el) el.scrollTop = el.scrollHeight;
  }, 10);

  const labels: Record<string, string> = {
    Idle: "",
    Recording: "Écoute…",
    Transcribing: "Transcription…",
    Paused: "En pause",
    Error: "Erreur",
    Session: "", // mode Session : pas d'overlay
  };

  onMount(() => {
    // L'overlay suit le thème choisi (light/dark/system) et la couleur d'accent.
    invoke<Appearance>("get_settings").then((s) => {
      invoke("set_window_theme", { theme: s.theme }).finally(() => applyAppearance(s));
    });
    const un1 = listen<string>("state-changed", (e) => {
      if (e.payload === "Session" && state !== "Session") sessionStart = Date.now();
      if (e.payload !== "Session" || state !== "Session") diarizing = false;
      if (e.payload === "Recording" && state !== "Recording") {
        partial = ""; // nouvelle transcription
        wave = new Array(WAVE_BARS).fill(0);
        loadAppearance(); // réglages modifiés depuis la dernière dictée
      }
      state = e.payload;
    });
    // Instantané du texte en cours (stream natif ou fenêtre batch) : il
    // REMPLACE l'affichage précédent, il ne s'y ajoute pas.
    const un4 = listen<string>("preview-text", (e) => {
      partial = e.payload.slice(-400);
      scrollEnd();
    });
    const un2 = listen<number>("audio-level", (e) => {
      level = e.payload;
      peak = Math.max(peak, e.payload);
    });
    const un5 = listen<string>("pill-align", (e) => (pillAlign = e.payload));
    const un6 = listen<boolean>("session-diarizing", (e) => (diarizing = e.payload));
    const un3 = listen<string>("error", (e) => {
      error = e.payload;
      setTimeout(() => (error = ""), 3000);
    });
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
      un3.then((f) => f());
      un4.then((f) => f());
      un5.then((f) => f());
      un6.then((f) => f());
    };
  });
</script>

{#if state === "Session"}
  <div class="pill-wrap" style:justify-content={pillAlign === "left" ? "flex-start" : pillAlign === "right" ? "flex-end" : "center"}>
    {#if diarizing}
      <div class="pill" title="Identification des intervenants"><span class="rec busy"></span><span>Analyse…</span></div>
    {:else}
      <div class="pill" title="Session en cours"><span class="rec"></span><span class="num">{elapsed}</span></div>
    {/if}
  </div>
{:else}
<div class="overlay" class:hidden={labels[state] === ""}>
  {#if labels[state] !== ""}
    <div class="row">
      <span class="dot {state.toLowerCase()}"></span>
      <span class="text">{labels[state]}</span>
      {#if error}
        <span class="err">{error}</span>
      {:else if meterStyle === "wave"}
        <span class="wave" aria-hidden="true">
          {#each wave as v}
            <span class="wbar" style="height: {Math.max(2, waveHeight(v) * 18)}px"></span>
          {/each}
        </span>
      {/if}
    </div>
    {#if partial}
      <div class="partial">{partial}</div>
    {/if}
    {#if meterStyle !== "wave"}
      <div class="meter">
        <div class="fill" style="width: {Math.min(100, level * 600)}%"></div>
      </div>
    {/if}
  {/if}
</div>
{/if}

<style>
  .pill-wrap {
    height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--overlay-bg, rgba(18, 18, 22, 0.92));
    border: 1px solid var(--border);
    color: var(--text-2);
    font-family: system-ui, sans-serif;
    font-size: 12px;
    opacity: 0.9;
  }
  .pill .rec { width: 8px; height: 8px; border-radius: 50%; background: #e81123; }
  .pill .num { font-variant-numeric: tabular-nums; }
  .pill .rec.busy { background: #f5a623; animation: pulse 1.2s ease-in-out infinite; }
  .overlay {
    height: 100vh;
    padding: 12px 16px;
    box-sizing: border-box;
    background: var(--overlay-bg, rgba(18, 18, 22, 0.92));
    border: 1px solid var(--border);
    border-radius: 8px;
    color: var(--text);
    font-family: system-ui, sans-serif;
    font-size: 14px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 8px;
  }
  .overlay.hidden {
    opacity: 0;
    pointer-events: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #555;
  }
  .dot.recording {
    background: var(--accent);
    animation: pulse 1.2s ease-in-out infinite;
  }
  .dot.transcribing {
    background: #f5a623;
  }
  .text {
    flex: 1;
  }
  .err {
    color: #ffb4b4;
    font-size: 12px;
  }
  .partial {
    max-height: 56px;
    overflow-y: auto;
    scrollbar-width: none;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-2);
  }
  .partial::-webkit-scrollbar { display: none; }
  .meter {
    height: 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.08);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 60ms linear;
  }
  /* Ondes : barres centrées sur une ligne médiane (elles grandissent vers le
     haut ET vers le bas), les plus anciennes s'estompent à gauche. */
  .wave {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 18px;
    -webkit-mask-image: linear-gradient(to right, transparent, #000 35%);
    mask-image: linear-gradient(to right, transparent, #000 35%);
  }
  .wbar {
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
    transition: height 50ms linear;
  }
  @keyframes pulse {
    50% {
      opacity: 0.4;
    }
  }
</style>
