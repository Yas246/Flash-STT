<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";

  type Entry = {
    id: string; repo: string; name: string; description: string;
    size_mb: number; installed: boolean; active: boolean; kind: string;
  };
  type Progress = { id: string; downloaded: number; total: number };
  type HfRepo = { repo: string; downloads: number; likes: number };
  type HfFile = { file: string; size_mb: number; repo: string };

  let entries = $state<Entry[]>([]);
  let progress = $state<Record<string, Progress>>({});
  let pausedIds = $state<Record<string, boolean>>({});
  let error = $state("");
  let busyLoad = $state(false);
  let hfQuery = $state("");
  let hfRepos = $state<HfRepo[]>([]);
  let hfFiles = $state<Record<string, HfFile[]>>({});
  let hfLoading = $state(false);
  let hfOpen = $state("");
  let hfTimer: ReturnType<typeof setTimeout> | undefined;

  let downloaded = $derived(entries.filter((e) => e.installed));
  let downloadedIds = $derived(new Set(entries.filter((e) => e.installed).map((e) => e.id)));

  // Le modèle choisi est-il téléchargé ? Sinon, bandeau en haut de page.
  let ready = $state(true);
  let readyModel = $state("");

  function refresh() {
    invoke<Entry[]>("catalog_state").then((v) => (entries = v));
    invoke<{ model: string; ready: boolean }>("model_ready").then((r) => {
      ready = r.ready;
      readyModel = r.model;
    });
  }

  function fmtMb(mb: number) {
    return mb >= 1024 ? (mb / 1024).toFixed(1) + " Go" : mb + " Mo";
  }

  onMount(() => {
    refresh();
    searchHf(); // fetch automatique de la liste compatible en ligne
    const un1 = listen<Progress>("download-progress", (e) => {
      progress[e.payload.id] = e.payload;
    });
    const un2 = listen<string>("download-done", (e) => {
      const p = { ...progress };
      delete p[e.payload];
      progress = p;
      refresh();
    });
    const un3 = listen<string>("model-status", () => refresh());
    listen<{ id: string; error: string }>("download-error", (e) => {
      // emit serde_json::json! -> le payload arrive déjà en objet (JSON.parse
      // sur un objet throw et tuait tout le handler : Pause/Annuler inertes).
      const d = typeof e.payload === "string"
        ? JSON.parse(e.payload || "{}")
        : (e.payload ?? { id: "", error: "" });
      if (d.error === "paused") {
        const p = { ...progress };
        delete p[d.id];
        progress = p;
        pausedIds = { ...pausedIds, [d.id]: true };
        return;
      }
      if (d.error === "annulé" || d.error === "annule") {
        // Annulation : le .part est supprimé côté backend, on repart du bouton
        // Télécharger, pas une erreur à afficher.
        const p = { ...progress };
        delete p[d.id];
        progress = p;
        refresh();
        return;
      }
      if (pausedIds[d.id]) {
        // une reprise venait de démarrer, l'erreur concerne autre chose
        const p = { ...pausedIds };
        delete p[d.id];
        pausedIds = p;
      }
      error = d.error || "Erreur de téléchargement";
    });
    return () => {
      un1.then((f) => f());
      un2.then((f) => f());
      un3.then((f) => f());
    };
  });

  async function activer(id: string) {
    busyLoad = true;
    error = "";
    try {
      await invoke("set_model", { id });
    } catch (e) {
      error = String(e);
    }
    busyLoad = false;
    refresh();
  }

  function telecharger(repo: string, id: string) {
    error = "";
    const p = { ...pausedIds };
    delete p[id];
    pausedIds = p;
    invoke("download_model", { repo, id }).catch((e) => (error = String(e)));
  }

  function mettreEnPause(id: string) {
    invoke("pause_download");
    // Le backend confirme via download-error("paused") -> badge + Reprendre.
    void id;
  }

  async function searchHf() {
    if (hfLoading) return; // une recherche est déjà en vol
    hfLoading = true;
    error = "";
    try {
      hfRepos = await invoke<HfRepo[]>("hf_search", { query: hfQuery });
    } catch (e) {
      error = String(e);
    }
    hfLoading = false;
  }

  function onQueryInput() {
    clearTimeout(hfTimer);
    hfTimer = setTimeout(searchHf, 500);
  }

  async function toggleRepo(repo: string) {
    if (hfOpen === repo) {
      hfOpen = "";
      return;
    }
    hfOpen = repo;
    if (!hfFiles[repo]) {
      try {
        hfFiles[repo] = await invoke<HfFile[]>("hf_files", { repo });
      } catch (e) {
        error = String(e);
      }
    }
  }

  function fmtNum(n: number) {
    return n >= 1000 ? (n / 1000).toFixed(n >= 10000 ? 0 : 1) + "k" : String(n);
  }
  function pct(p: Progress) {
    return p.total > 0 ? Math.min(100, (p.downloaded / p.total) * 100) : 0;
  }
  function fmtBytes(b: number) {
    return b > 1e9 ? (b / 1e9).toFixed(2) + " Go" : (b / 1e6).toFixed(0) + " Mo";
  }
</script>
{#if error}
  <div class="errbar">{error}</div>
{/if}

{#if !ready}
  <div class="notice" role="status">
    <strong>Télécharge un modèle pour commencer à transcrire.</strong>
    <span>
      {downloaded.length === 0
        ? "Aucun modèle de transcription n'est encore sur ce PC."
        : `Le modèle choisi (${readyModel}) n'est pas sur ce PC : choisis-en un déjà téléchargé ou télécharge-le.`}
      Le premier modèle téléchargé devient automatiquement le modèle actif. Small (466 Mo) convient à la plupart des PC.
    </span>
  </div>
{/if}

{#if downloaded.length > 0}
  <h2 class="section">Déjà téléchargés</h2>
  {#each downloaded as m}
    <div class="card model" class:active={m.active}>
      <div class="head">
        <div>
          <h3>
            {m.name}
            {#if m.kind === "streaming"}<span class="streambadge">Streaming natif</span>{/if}
            {#if m.kind === "gguf"}<span class="streambadge">GGUF</span>{/if}
            <span class="size num">{fmtMb(m.size_mb)}</span>
          </h3>
          <p class="desc">{m.description}</p>
        </div>
        <div class="actions">
          {#if m.active}
            <span class="tag active-tag">Actif</span>
          {:else}
            <button class="btn primary" onclick={() => activer(m.id)} disabled={busyLoad}>
              Activer
            </button>
          {/if}
        </div>
      </div>
    </div>
  {/each}
{/if}

<h2 class="section">Recommandés</h2>

{#each entries.filter((m) => !downloadedIds.has(m.id)) as m}
  <div class="card model" class:active={m.active}>
    <div class="head">
      <div>
        <h3>{m.name} <span class="size num">{fmtMb(m.size_mb)}</span></h3>
        <p class="desc">{m.description}</p>
      </div>
      <div class="actions">
        {#if progress[m.id]}
          <span class="pct num">{pct(progress[m.id]).toFixed(0)}%</span>
        {:else if m.active}
          <span class="tag active-tag">Actif</span>
        {:else if m.installed}
          <button class="btn primary" onclick={() => activer(m.id)} disabled={busyLoad}>
            Activer
          </button>
        {:else}
          <button class="btn" onclick={() => telecharger(m.repo, m.id)}>
            Télécharger
          </button>
        {/if}
      </div>
    </div>
    {#if progress[m.id]}
      <div class="bar"><div class="fill" style="width: {pct(progress[m.id])}%"></div></div>
      <div class="dl-row">
        <p class="dl num">{fmtBytes(progress[m.id].downloaded)} / {fmtBytes(progress[m.id].total)}</p>
        <button class="btn" onclick={() => mettreEnPause(m.id)}>Pause</button>
        <button class="btn" onclick={() => invoke("cancel_download")}>Annuler</button>
      </div>
    {:else if pausedIds[m.id]}
      <div class="dl-row">
        <span class="paused-tag">En pause</span>
        <button class="btn primary" onclick={() => telecharger(m.repo, m.id)}>Reprendre</button>
      </div>
    {/if}
  </div>
{/each}

<div class="card">
  <h2>Plus de modèles sur Hugging Face</h2>
  <p class="desc" style="margin: 0 0 10px">
    La liste ci-dessous est récupérée en ligne automatiquement : tous les repos
    compatibles whisper.cpp. Utilise la recherche pour affiner.
  </p>
  <input
    type="search"
    placeholder="Rechercher n'importe quel modèle sur Hugging Face…"
    bind:value={hfQuery}
    oninput={onQueryInput}
    style="width: 100%"
  />
  {#if hfLoading}
    <p class="desc" style="margin: 10px 0 0">Recherche…</p>
  {:else if hfRepos.length > 0}
    <div class="repos">
      {#each hfRepos as r}
        <div class="repo">
          <button class="repohead" onclick={() => toggleRepo(r.repo)}>
            <span class="reponame">{r.repo}</span>
            <span class="repometa num">⬇ {fmtNum(r.downloads)} · ♥ {r.likes}</span>
          </button>
          {#if hfOpen === r.repo}
            <div class="files">
              {#each hfFiles[r.repo] ?? [] as f}
                <div class="file">
                  <span class="num">{f.file}</span>
                  <span class="desc num">{fmtMb(f.size_mb)}</span>
                  {#if progress[f.file]}
                    <span class="pct num">{pct(progress[f.file]).toFixed(0)}%</span>
                  {:else}
                    <button class="btn" onclick={() => telecharger(r.repo, f.file)}>
                      Télécharger
                    </button>
                  {/if}
                </div>
              {/each}
              {#if (hfFiles[r.repo] ?? []).length === 0}
                <p class="desc">Aucun fichier .bin/.ggml dans ce repo.</p>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {:else}
    <p class="desc" style="margin: 10px 0 0">Chargement de la liste en ligne…</p>
  {/if}
</div>

<style>
  .section { font-size: 14px; font-weight: 600; margin: 4px 0 0; }
  .repos { display: flex; flex-direction: column; gap: 6px; margin-top: 12px; }
  .repo { border: 1px solid var(--border); border-radius: var(--r); overflow: hidden; }
  .repohead {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    border: none;
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
    cursor: pointer;
    text-align: left;
  }
  .repohead:hover { background: var(--layer-hover); }
  .reponame { font-family: "Cascadia Mono", ui-monospace, monospace; font-size: 12px; }
  .repometa { font-size: 11px; color: var(--text-3); }
  .files { border-top: 1px solid var(--border); padding: 6px 12px; }
  .file {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    font-size: 12px;
  }
  .file > span:first-child { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .model.active { border-color: rgba(96, 205, 255, 0.45); }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  h3 { margin: 0; font-size: 15px; }
  .size { font-size: 12px; color: var(--text-3); font-weight: 400; margin-left: 6px; }
  .streambadge {
    font-size: 11px;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: 999px;
    padding: 1px 8px;
    font-weight: 400;
    margin-left: 6px;
    vertical-align: middle;
  }
  .desc { margin: 6px 0 0; font-size: 13px; color: var(--text-2); line-height: 1.5; }
  .actions { display: flex; align-items: center; gap: 10px; flex-shrink: 0; }
  .tag {
    font-size: 12px; border-radius: 999px; padding: 4px 12px;
    border: 1px solid var(--border); color: var(--text-2);
  }
  .active-tag { background: rgba(63, 185, 111, 0.12); color: var(--ok); border-color: rgba(63,185,111,.3); }
  .bar { margin-top: 14px; height: 6px; border-radius: 3px; background: rgba(255,255,255,.08); overflow: hidden; }
  .fill { height: 100%; background: var(--accent); transition: width 200ms ease; }
  .dl { margin: 6px 0 0; font-size: 11px; color: var(--text-3); }
  .dl-row { display: flex; align-items: center; gap: 8px; margin-top: 8px; justify-content: flex-end; }
  .dl-row .btn { font-size: 12px; padding: 4px 12px; }
  .paused-tag { font-size: 12px; color: var(--accent); }
  .pct { font-size: 12px; color: var(--accent); font-family: ui-monospace, monospace; }
  .errbar {
    background: rgba(229, 72, 77, 0.1); border: 1px solid rgba(229,72,77,.3);
    color: #ffb4b4; border-radius: var(--r); padding: 10px 14px; font-size: 13px;
  }
  .notice {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 14px;
    border: 1px solid var(--accent);
    border-radius: var(--r-lg);
    background: var(--accent-soft);
    font-size: 12px;
    color: var(--text-2);
  }
  .notice strong { color: var(--text); font-size: 13px; }
</style>
