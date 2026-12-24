<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";
  import { Info, Clock, ScrollText, RotateCcw, Folder, Languages, AppWindow, Palette, Monitor, Database } from "lucide-svelte";
  import { save as saveDialog } from "@tauri-apps/plugin-dialog";
  import FluentSelect from "../FluentSelect.svelte";
  import { Cpu } from "lucide-svelte";

  const POSITIONS: [string, [string, string]][] = [
    ["top-left", ["start", "start"]],
    ["top-center", ["center", "start"]],
    ["top-right", ["end", "start"]],
    ["bottom-left", ["start", "end"]],
    ["bottom-center", ["center", "end"]],
    ["bottom-right", ["end", "end"]],
  ];

  type Settings = {
    language: string; close_to_tray: boolean; accent: string;
    log_level: string; max_recording_s: number; start_minimized: boolean;
    [k: string]: unknown;
  };
  let settings = $state<Settings | null>(null);
  let info = $state<Record<string, string> | null>(null);
  let logs = $state<string[]>([]);
  let saved = $state(false);
  let autostart = $state(false);

  // Collecte de données (fine-tuning) : état, compteur, export.
  type CollectInfo = { enabled: boolean; contributor: string; count: number; seconds: number; bytes: number };
  let collect = $state<CollectInfo | null>(null);
  let collectMsg = $state("");
  let collectBusy = $state(false);

  // La collecte s'écrit côté Rust : on garde la copie locale des réglages à
  // jour, sinon le prochain save() l'écraserait avec l'ancienne valeur.
  function applyCollect(c: CollectInfo) {
    collect = c;
    if (settings) settings = { ...settings, data_collection: c.enabled, collect_contributor: c.contributor };
  }

  async function toggleCollect() {
    if (!collect) return;
    collectMsg = "";
    applyCollect(await invoke<CollectInfo>("set_collect", { on: !collect.enabled }));
  }

  async function exportCollect() {
    if (!collect) return;
    collectMsg = "";
    const day = new Date().toISOString().slice(0, 10);
    const dest = await saveDialog({
      defaultPath: `flashstt-collecte-${collect.contributor || "anonyme"}-${day}.zip`,
      filters: [{ name: "Archive zip", extensions: ["zip"] }],
    });
    if (!dest) return;
    collectBusy = true;
    try {
      const n = await invoke<number>("collect_export", { dest });
      collectMsg = `${n} enregistrement${n > 1 ? "s" : ""} exporté${n > 1 ? "s" : ""} : ${dest.split(/[\\/]/).pop()}`;
    } catch (e) {
      collectMsg = `Export impossible : ${e}`;
    } finally {
      collectBusy = false;
    }
  }

  async function clearCollect() {
    if (!collect || collect.count === 0) return;
    if (!confirm(`Supprimer définitivement les ${collect.count} enregistrements collectés ? Pense à les exporter avant.`)) return;
    collectMsg = "";
    try {
      applyCollect(await invoke<CollectInfo>("collect_clear"));
    } catch (e) {
      collectMsg = `Suppression impossible : ${e}`;
    }
  }

  function fmtDuration(sec: number): string {
    const m = Math.floor(sec / 60);
    const h = Math.floor(m / 60);
    if (h > 0) return `${h} h ${String(m % 60).padStart(2, "0")} min`;
    if (m > 0) return `${m} min ${String(Math.round(sec % 60)).padStart(2, "0")} s`;
    return `${Math.round(sec)} s`;
  }

  function fmtSize(b: number): string {
    if (b >= 1e9) return `${(b / 1e9).toFixed(1).replace(".", ",")} Go`;
    if (b >= 1e6) return `${(b / 1e6).toFixed(1).replace(".", ",")} Mo`;
    return `${Math.round(b / 1e3)} Ko`;
  }
  let timer: ReturnType<typeof setInterval> | undefined;
  let logsEl: HTMLElement | undefined = $state();
  let autoScroll = $state(true);

  const LANGS = [
    { id: "auto", name: "Auto-détection" },
    { id: "fr", name: "Français" },
    { id: "en", name: "Anglais" },
    { id: "es", name: "Espagnol" },
    { id: "de", name: "Allemand" },
    { id: "it", name: "Italien" },
    { id: "pt", name: "Portugais" },
  ];
  const ACCENTS: Record<string, { dark: string; light: string }> = {
    blue: { dark: "#60cdff", light: "#0067c0" },
    purple: { dark: "#b596ff", light: "#7141c8" },
    green: { dark: "#6ccb5f", light: "#0f7b0f" },
    orange: { dark: "#fcc66d", light: "#9d5d00" },
    pink: { dark: "#ff99c8", light: "#c9367f" },
  };

  function effectiveTheme(): "light" | "dark" {
    const t = settings?.theme ?? "system";
    if (t !== "system") return t as "light" | "dark";
    return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }

  function applyTheme() {
    const t = settings?.theme ?? "system";
    document.documentElement.dataset.theme = t;
    const eff = effectiveTheme();
    const c = (ACCENTS[settings?.accent ?? "blue"] ?? ACCENTS.blue)[eff];
    const root = document.documentElement;
    root.style.setProperty("--accent", c);
    root.style.setProperty("--accent-soft", eff === "dark" ? c + "1f" : c + "1a");
  }

  $effect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const fn = () => applyTheme();
    mq.addEventListener("change", fn);
    return () => mq.removeEventListener("change", fn);
  });

  async function save(patch: Partial<Settings>) {
    if (!settings) return;
    settings = { ...settings, ...patch };
    await invoke("save_settings", { settings });
    applyTheme();
    if (patch.log_level) await invoke("set_log_level", { level: patch.log_level });
    saved = true;
    setTimeout(() => (saved = false), 1500);
  }

  async function toggleAutostart() {
    if (autostart) await disable();
    else await enable();
    autostart = !autostart;
  }

  async function refreshLogs() {
    logs = await invoke<string[]>("get_log_tail", { lines: 200 });
    if (autoScroll && logsEl) logsEl.scrollTop = logsEl.scrollHeight;
  }

  async function reset() {
    if (!confirm("Réinitialiser tous les réglages ? Les modèles installés sont conservés.")) return;
    settings = await invoke<Settings>("reset_settings");
  }

  onMount(async () => {
    settings = await invoke<Settings>("get_settings");
    info = await invoke<Record<string, string>>("system_info");
    if (settings.theme !== "system") {
      await invoke("set_window_theme", { theme: settings.theme });
    }
    applyTheme();
    autostart = await isEnabled();
    collect = await invoke<CollectInfo>("collect_info");
    await refreshLogs();
    timer = setInterval(refreshLogs, 2000);
  });
  onDestroy(() => clearInterval(timer));
</script>

{#if settings}
  <div class="card">
    <h2>Transcription</h2>
    <div class="frow">
      <Languages size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Langue</div>
        <div class="desc">Fixe ta langue pour plus de vitesse ; auto-détection est plus lent.</div>
      </div>
      <FluentSelect
        value={settings.language}
        options={LANGS.map((l) => ({ value: l.id, label: l.name }))}
        onchange={(v) => save({ language: v })}
      />
    </div>
    <div class="frow">
      <Clock size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Durée maximale d'un enregistrement</div>
        <div class="desc">Au-delà, l'enregistrement s'arrête et la transcription démarre.</div>
      </div>
      <FluentSelect
        value={String(settings.max_recording_s)}
        options={[
          { value: "60", label: "1 minute" },
          { value: "120", label: "2 minutes" },
          { value: "300", label: "5 minutes" },
          { value: "600", label: "10 minutes" },
          { value: "0", label: "Aucune limite" },
        ]}
        onchange={(v) => save({ max_recording_s: +v })}
      />
    </div>
    <div class="frow">
      <Languages size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Prévisualisation fenêtre glissante (expérimental)</div>
        <div class="desc">Pour les modèles batch (Whisper .bin) : texte indicatif recalculé sur les dernières secondes — approximatif, désactivé par défaut. Les modèles streaming (Nemotron GGUF) affichent TOUJOURS leur prévisualisation mot à mot native, sans ce réglage.</div>
      </div>
      <button
        aria-label="Prévisualisation en direct"
        class="toggle"
        class:on={settings.partial_preview}
        onclick={() => save({ partial_preview: !settings!.partial_preview })}
      ></button>
    </div>
    <div class="frow">
      <Cpu size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Accélération GPU</div>
        <div class="desc">Modèles Whisper (.bin) et GGUF via transcribe.cpp — CUDA natif, un seul moteur unifié. Auto : GPU si présent, sinon CPU. Les modèles Nemotron/Parakeet ONNX tournent sur CPU (optimisé).</div>
      </div>
      <FluentSelect
        value={settings.engine_backend}
        options={[
          { value: "auto", label: "Auto (GPU si présent)" },
          { value: "cpu", label: "Forcer CPU" },
          { value: "cuda", label: "Forcer CUDA (VRAM)" },
        ]}
        onchange={(v) => save({ engine_backend: v })}
      />
    </div>
    <div class="frow">
      <Clock size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Déchargement automatique du modèle</div>
        <div class="desc">Libère la mémoire quand aucune transcription n'a lieu pendant ce délai. Le modèle se recharge à la prochaine utilisation.</div>
      </div>
      <FluentSelect
        value={String(settings.auto_unload_minutes)}
        options={[
          { value: "0", label: "Jamais" },
          { value: "1", label: "Après 1 minute" },
          { value: "5", label: "Après 5 minutes" },
          { value: "10", label: "Après 10 minutes" },
          { value: "30", label: "Après 30 minutes" },
        ]}
        onchange={(v) => save({ auto_unload_minutes: +v })}
      />
    </div>
  </div>

  <div class="card">
    <h2>Application</h2>
    <div class="frow">
      <AppWindow size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Démarrer avec Windows</div>
        <div class="desc">Se lance en arrière-plan à l'ouverture de session.</div>
      </div>
      <button aria-label="Démarrer avec Windows" class="toggle" class:on={autostart} onclick={toggleAutostart}></button>
    </div>
    <div class="frow" class:dim={!autostart}>
      <AppWindow size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Démarrer réduit</div>
        <div class="desc">
          Au démarrage de Windows, l'app reste dans la zone de notification sans ouvrir sa fenêtre.
          Lancée à la main, elle s'ouvre normalement.
        </div>
      </div>
      <button
        aria-label="Démarrer réduit"
        class="toggle"
        class:on={settings.start_minimized}
        disabled={!autostart}
        onclick={() => save({ start_minimized: !settings!.start_minimized })}
      ></button>
    </div>
    <div class="frow">
      <AppWindow size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Fermer = réduire dans le tray</div>
        <div class="desc">La fenêtre se cache au lieu de quitter l'app.</div>
      </div>
      <button
        aria-label="Fermer vers le tray"
        class="toggle"
        class:on={settings.close_to_tray}
        onclick={() => save({ close_to_tray: !settings!.close_to_tray })}
      ></button>
    </div>
    <div class="frow">
      <Monitor size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Position de l'overlay</div>
        <div class="desc">Où le panneau de transcription apparaît à l'écran.</div>
      </div>
      <div class="posgrid">
        {#each POSITIONS as [id, cell]}
          <button
            aria-label="Position {id}"
            class="poscell"
            class:sel={settings.overlay_position === id}
            title={id}
            onclick={() => {
              save({ overlay_position: id });
              invoke("position_overlay", { position: id });
            }}
          >
            <span class="dotin" style="justify-self: {cell[0]}; align-self: {cell[1]}"></span>
          </button>
        {/each}
      </div>
    </div>
    <div class="frow">
      <Monitor size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Position de la pastille de session</div>
        <div class="desc">Le petit indicateur ● durée affiché pendant une session.</div>
      </div>
      <div class="posgrid">
        {#each POSITIONS as [id, cell]}
          <button
            aria-label="Pastille {id}"
            class="poscell"
            class:sel={settings.session_pill_position === id}
            title={id}
            onclick={() => {
              save({ session_pill_position: id });
              invoke("position_session_pill", { position: id });
            }}
          >
            <span class="dotin pill" style="justify-self: {cell[0]}; align-self: {cell[1]}"></span>
          </button>
        {/each}
      </div>
    </div>
    <div class="frow">
      <Monitor size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Indicateur de niveau audio</div>
        <div class="desc">Affiché dans l'overlay pendant la dictée.</div>
      </div>
      <div class="seg">
        {#each [["bar", "Barre"], ["wave", "Ondes"]] as [id, name]}
          <button class="meterbtn" class:sel={(settings.meter_style ?? "bar") === id} onclick={() => save({ meter_style: id })}>
            {#if id === "bar"}
              <span class="glyph bar" aria-hidden="true"><span></span></span>
            {:else}
              <span class="glyph wave" aria-hidden="true">
                {#each [4, 8, 12, 7, 10, 5, 3] as h}<span style="height: {h}px"></span>{/each}
              </span>
            {/if}
            {name}
          </button>
        {/each}
      </div>
    </div>
    <div class="frow">
      <Palette size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Thème</div>
        <div class="desc">Système suit Windows automatiquement.</div>
      </div>
      <div class="seg">
        {#each [["system", "Système"], ["light", "Clair"], ["dark", "Sombre"]] as [id, name]}
          <button class:sel={settings.theme === id} onclick={() => save({ theme: id })}>{name}</button>
        {/each}
      </div>
    </div>
    <div class="frow">
      <Palette size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Couleur d'accent</div>
      </div>
      <div class="swatches">
        {#each Object.entries(ACCENTS) as [id, colors]}
          {@const eff = effectiveTheme()}
          <button
            aria-label="Accent {id}"
            class="swatch"
            style="background: {colors[eff]}"
            class:sel={settings.accent === id}
            onclick={() => save({ accent: id })}
          ></button>
        {/each}
      </div>
    </div>
  </div>

  {#if collect}
    <div class="card">
      <h2>Collecte de données</h2>
      <div class="frow">
        <Database size={16} strokeWidth={1.5} class="ic" />
        <div class="grow">
          <div class="label">Contribuer à l'amélioration des modèles</div>
          <div class="desc">
            Chaque dictée est conservée sur ce PC : l'audio (16 kHz) et son texte, pour entraîner des
            modèles qui comprennent mieux notre accent et notre vocabulaire. Les sessions ne sont pas
            collectées. Rien n'est envoyé automatiquement : tu exportes un zip et tu le transmets toi-même.
          </div>
        </div>
        <button
          aria-label="Contribuer à l'amélioration des modèles"
          class="toggle"
          class:on={collect.enabled}
          onclick={toggleCollect}
        ></button>
      </div>
      {#if collect.enabled || collect.count > 0}
        <div class="collect">
          <div class="num cstats">
            {collect.count} enregistrement{collect.count > 1 ? "s" : ""} · {fmtDuration(collect.seconds)} · {fmtSize(collect.bytes)}
            {#if collect.contributor}<span class="cid" title="Identifiant anonyme du contributeur">· ID {collect.contributor}</span>{/if}
          </div>
          <div class="cactions">
            <button class="btn" disabled={collect.count === 0 || collectBusy} onclick={exportCollect}>
              {collectBusy ? "Export…" : "Exporter (zip)"}
            </button>
            <button class="btn" onclick={() => invoke("open_collect_folder")}>Ouvrir le dossier</button>
            <button class="btn" disabled={collect.count === 0} onclick={clearCollect}>Tout supprimer</button>
          </div>
          {#if collectMsg}<p class="cmsg">{collectMsg}</p>{/if}
        </div>
      {/if}
    </div>
  {/if}

  <div class="card">
    <h2>Journal</h2>
    <div class="frow">
      <ScrollText size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="label">Niveau de log</div>
        <div class="desc">Debug = détaillé (FSM, threads) — utile pour diagnostiquer.</div>
      </div>
      <FluentSelect
        value={settings.log_level}
        options={[
          { value: "info", label: "Info" },
          { value: "debug", label: "Debug" },
          { value: "warn", label: "Warnings" },
          { value: "off", label: "Off" },
        ]}
        onchange={(v) => save({ log_level: v })}
      />
    </div>
    <div class="frow">
      <Folder size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <label class="label follow"><input type="checkbox" bind:checked={autoScroll} /> Suivre le journal</label>
      </div>
      <button class="btn" onclick={() => invoke("open_logs_folder")}>Ouvrir le dossier</button>
    </div>
    <pre bind:this={logsEl} class="logs">{logs.join("\n")}</pre>
  </div>

  {#if info}
    <div class="card">
      <h2>À propos</h2>
      {#each Object.entries(info) as [k, v]}
        <div class="frow"><span class="desc grow">{k}</span><span class="num">{v}</span></div>
      {/each}
    </div>
  {/if}

  <div class="card">
    <h2>Réinitialiser</h2>
    <div class="frow">
      <RotateCcw size={16} strokeWidth={1.5} class="ic" />
      <div class="grow">
        <div class="desc">Tous les réglages reviennent aux valeurs par défaut. Les modèles installés sont conservés.</div>
      </div>
      <button class="btn danger" onclick={reset}>Réinitialiser</button>
    </div>
  </div>

  {#if saved}
    <div class="savednote">Réglages enregistrés ✓</div>
  {/if}
{/if}

<style>
  .ic { color: var(--text-3); flex-shrink: 0; }
  .frow {
    min-height: 40px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 0;
  }
  .frow + .frow { border-top: 1px solid var(--border); }
  .grow { flex: 1; min-width: 0; }
  select { min-width: 170px; }
  .seg { display: flex; border: 1px solid var(--border); border-radius: var(--r); overflow: hidden; }
  .seg button {
    padding: 6px 14px;
    border: none;
    background: transparent;
    color: var(--text-2);
    font-family: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .seg button.sel { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .meterbtn { display: inline-flex; align-items: center; gap: 7px; }
  .glyph { display: inline-flex; align-items: center; height: 12px; }
  .glyph.bar { width: 16px; height: 3px; border-radius: 2px; background: currentColor; opacity: 0.35; overflow: hidden; }
  .glyph.bar span { display: block; width: 60%; height: 100%; background: currentColor; }
  .glyph.wave { gap: 1.5px; }
  .glyph.wave span { width: 2px; border-radius: 1px; background: currentColor; }
  .posgrid {
    display: grid;
    grid-template-columns: repeat(3, 44px);
    grid-template-rows: repeat(2, 26px);
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: var(--r);
  }
  .poscell {
    display: grid;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--layer);
    cursor: pointer;
    padding: 2px;
  }
  .poscell:hover { background: var(--layer-hover); }
  .poscell.sel { border-color: var(--accent); background: var(--accent-soft); }
  .dotin { width: 8px; height: 5px; border-radius: 2px; background: var(--text-3); }
  .poscell.sel .dotin { background: var(--accent); }
  .dotin.pill { width: 6px; height: 6px; border-radius: 50%; }
  .swatches { display: flex; gap: 8px; }
  .swatch {
    width: 24px; height: 24px; border-radius: 50%;
    border: 2px solid transparent; cursor: pointer;
  }
  .swatch.sel { border-color: var(--text); }
  .follow { display: flex; align-items: center; gap: 6px; cursor: pointer; }
  .logs {
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid var(--border);
    border-radius: var(--r);
    padding: 10px 12px;
    max-height: 220px;
    overflow-y: auto;
    font-family: "Cascadia Mono", ui-monospace, monospace;
    font-size: 11px;
    line-height: 1.5;
    color: var(--text-3);
    white-space: pre-wrap;
    margin: 10px 0 0;
  }
  .card .savednote { margin-top: 8px; }
  .frow.dim .label, .frow.dim .desc { opacity: 0.55; }
  .collect { padding: 4px 0 2px 28px; display: flex; flex-direction: column; gap: 10px; }
  .cstats { font-size: 12px; color: var(--text-2); }
  .cid { color: var(--text-3); }
  .cactions { display: flex; gap: 8px; flex-wrap: wrap; }
  .cmsg { margin: 0; font-size: 12px; color: var(--text-2); overflow-wrap: anywhere; }
</style>
