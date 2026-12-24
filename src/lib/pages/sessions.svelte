<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import {
    session, diar, initSession, toggleSession, patchSettings, downloadDiarModel, setDiarize,
  } from "../session.svelte.js";

  type Settings = { session_source: string; hotkey_session: string; [k: string]: unknown };
  let settings = $state<Settings | null>(null);
  let copied = $state(false);
  // Défilement auto vers la fin quand le texte arrive, sauf si l'utilisateur
  // est remonté lire plus haut.
  let textEl = $state<HTMLDivElement | undefined>();
  let stick = true;
  $effect(() => {
    void session.text;
    if (textEl && stick) textEl.scrollTop = textEl.scrollHeight;
  });

  async function setSource(source: string) {
    if (!settings) return;
    settings = { ...settings, session_source: source };
    settings = (await patchSettings({ session_source: source })) as Settings;
  }

  async function copy() {
    await navigator.clipboard.writeText(session.text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  // Sessions précédentes : liste (plus récentes d'abord) et session dépliée.
  type Entry = { name: string; words: number; speakers: number; preview: string };
  let history = $state<Entry[]>([]);
  let openName = $state("");
  let openText = $state("");
  let histCopied = $state(false);
  let histError = $state("");

  function loadHistory() {
    invoke<Entry[]>("list_sessions")
      .then((list) => (history = list))
      .catch((e) => (histError = String(e)));
  }

  // Au chargement, puis à chaque session enregistrée (nouveau chemin).
  $effect(() => {
    void session.path;
    loadHistory();
  });

  async function toggleEntry(name: string) {
    histError = "";
    if (openName === name) {
      openName = "";
      return;
    }
    openName = name;
    openText = "";
    try {
      openText = await invoke<string>("read_session", { name });
    } catch (e) {
      histError = String(e);
      loadHistory(); // fichier supprimé entre-temps : on rafraîchit la liste
    }
  }

  async function openEntry(name: string, reveal: boolean) {
    histError = "";
    try {
      await invoke("open_session", { name, reveal });
    } catch (e) {
      histError = String(e);
    }
  }

  async function copyEntry() {
    await navigator.clipboard.writeText(openText);
    histCopied = true;
    setTimeout(() => (histCopied = false), 1500);
  }

  // « session-2026-12-20_15-25-35.txt » → « Aujourd'hui · 15:25 »,
  // « Hier · 09:10 », « Samedi 19 décembre · 11:02 » (+ année si différente).
  function when(name: string): string {
    const m = name.match(/^session-(\d{4})-(\d{2})-(\d{2})_(\d{2})-(\d{2})-(\d{2})/);
    if (!m) return name;
    const d = new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]);
    const today = new Date();
    const days = Math.round(
      (new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() -
        new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()) / 86_400_000,
    );
    const time = d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
    if (days === 0) return `Aujourd'hui · ${time}`;
    if (days === 1) return `Hier · ${time}`;
    const date = d.toLocaleDateString("fr-FR", {
      weekday: "long",
      day: "numeric",
      month: "long",
      year: d.getFullYear() === today.getFullYear() ? undefined : "numeric",
    });
    return `${date.charAt(0).toUpperCase()}${date.slice(1)} · ${time}`;
  }

  function meta(e: Entry): string {
    const words = `${e.words.toLocaleString("fr-FR")} mot${e.words > 1 ? "s" : ""}`;
    return e.speakers > 0 ? `${words} · ${e.speakers} intervenant${e.speakers > 1 ? "s" : ""}` : words;
  }

  onMount(() => {
    initSession();
    invoke<Settings>("get_settings").then((s) => (settings = s));
  });
</script>

{#if settings}
  <div class="card">
    <h2>Source</h2>
    <div class="modes">
      {#each [
        { id: "pc", name: "Son du PC", desc: "Ce qui sort des haut-parleurs ou du casque" },
        { id: "both", name: "Son du PC + micro", desc: "Le PC et ta voix, mélangés" },
      ] as m}
        <button
          class="mode"
          class:sel={settings.session_source === m.id}
          disabled={session.running}
          onclick={() => setSource(m.id)}
        >
          <strong>{m.name}</strong>
          <span>{m.desc}</span>
        </button>
      {/each}
    </div>
    {#if settings.session_source === "both"}
      <p class="note warn">
        Casque obligatoire : sans casque, le micro recapte les haut-parleurs et
        tout est transcrit en double.
      </p>
    {:else}
      <p class="note">Le micro n'est pas capté dans ce mode : ta voix ne sera pas transcrite.</p>
    {/if}
  </div>

  <div class="card">
    <div class="row">
      <div class="grow">
        <div class="label">Identifier les intervenants</div>
        <div class="desc">
          À l'arrêt, le texte est découpé par personne (jusqu'à 8), avec le moment de chaque prise de parole : « [02:15] Intervenant 1 : … ».
        </div>
      </div>
      {#if diar.installed}
        <button
          aria-label="Identifier les intervenants"
          class="toggle"
          class:on={diar.enabled}
          disabled={session.running}
          onclick={() => setDiarize(!diar.enabled)}
        ></button>
      {:else if diar.progress >= 0}
        <span class="num pct">Téléchargement… {diar.progress} %</span>
      {:else}
        <button class="btn" disabled={!diar.id} onclick={downloadDiarModel}>
          Télécharger le modèle ({diar.size_mb} Mo)
        </button>
      {/if}
    </div>
    {#if diar.error}<p class="note warn">{diar.error}</p>{/if}
  </div>

  <div class="card">
    <div class="row">
      <div>
        <div class="label">
          {session.diarizing ? "Identification des intervenants…" : session.running ? "Session en cours" : "Prêt"}
        </div>
        <div class="desc">
          Raccourci <span class="kbd">{settings.hotkey_session}</span> — le texte s'affiche ici, il n'est pas tapé dans l'app au focus.
        </div>
      </div>
      <button
        class="btn"
        class:primary={!session.running}
        class:danger={session.running}
        disabled={session.diarizing}
        onclick={toggleSession}
      >
        {session.running ? "Arrêter" : "Démarrer"}
      </button>
    </div>
    {#if session.running}
      <div class="meter"><div class="fill" style="width: {Math.min(100, session.level * 600)}%"></div></div>
    {/if}
    {#if session.error}<p class="note warn">{session.error}</p>{/if}
  </div>

  <div class="card">
    <div class="thead">
      <h2>Transcription</h2>
      <div class="actions">
        <button class="btn" disabled={!session.text} onclick={copy}>{copied ? "Copié ✓" : "Copier"}</button>
        <button class="btn" onclick={() => invoke("open_sessions_folder")}>Ouvrir le dossier</button>
      </div>
    </div>
    <div
      class="text"
      class:empty={!session.text}
      bind:this={textEl}
      onscroll={() => {
        if (textEl) stick = textEl.scrollHeight - textEl.scrollTop - textEl.clientHeight < 40;
      }}
    >
      {session.text || (session.running ? "En écoute…" : "Aucune transcription pour l'instant.")}
    </div>
    <p class="foot" title={session.path || undefined}>
      {#if session.path}
        Enregistrée : {session.path.split(/[\\/]/).pop()}
      {:else if session.diarizing}
        Identification des intervenants : le texte va être découpé par personne.
      {:else if session.running}
        Le texte arrive par tranches d'environ 20 à 30 secondes.
      {:else}
        Chaque session est enregistrée en .txt à l'arrêt.
      {/if}
    </p>
  </div>

  <div class="card">
    <div class="thead"><h2>Sessions précédentes</h2></div>
    {#if histError}<p class="note warn">{histError}</p>{/if}
    {#if history.length === 0}
      <p class="note empty-hist">Aucune session enregistrée pour l'instant.</p>
    {:else}
      <ul class="hist">
        {#each history as h (h.name)}
          {@const open = openName === h.name}
          <li class:open>
            <button class="hrow" aria-expanded={open} title={h.name} onclick={() => toggleEntry(h.name)}>
              <span class="hhead">
                <strong>{when(h.name)}</strong>
                <span class="num">{meta(h)}</span>
              </span>
              {#if !open}<span class="prev">{h.preview}</span>{/if}
            </button>
            {#if open}
              <div class="hbody">
                <div class="text">{openText || "Chargement…"}</div>
                <div class="actions">
                  <button class="btn" disabled={!openText} onclick={copyEntry}>{histCopied ? "Copié ✓" : "Copier"}</button>
                  <button class="btn" onclick={() => openEntry(h.name, false)}>Ouvrir</button>
                  <button class="btn" onclick={() => openEntry(h.name, true)}>Afficher dans le dossier</button>
                </div>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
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
  .mode:disabled { cursor: default; opacity: 0.6; }
  .mode strong { color: var(--text); font-size: 13px; }
  .mode.sel { border-color: var(--accent); background: var(--accent-soft); }
  .note { margin: 12px 0 0; font-size: 12px; color: var(--text-2); }
  .note.warn {
    padding: 8px 10px;
    border-radius: var(--r);
    background: var(--accent-soft);
    color: var(--text);
  }
  .thead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .thead h2 { margin: 0; font-size: 14px; line-height: 20px; font-weight: 600; }
  .actions { display: flex; gap: 8px; flex-shrink: 0; }
  .pct { font-size: 12px; color: var(--text-2); flex-shrink: 0; }
  .foot {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meter {
    margin-top: 10px;
    height: 6px;
    border-radius: 3px;
    background: var(--layer);
    overflow: hidden;
  }
  .fill { height: 100%; background: var(--accent); transition: width 60ms linear; }
  .text {
    min-height: 140px;
    max-height: 360px;
    overflow-y: auto;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--bg);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    font-size: 13px;
    line-height: 1.55;
    color: var(--text);
    user-select: text;
  }
  .text.empty { color: var(--text-3); font-style: italic; }
  .empty-hist { margin-top: 0; }
  .hist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hist li {
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--layer);
  }
  .hist li.open { border-color: var(--accent); }
  .hrow {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 9px 12px;
    border: 0;
    border-radius: var(--r);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .hrow:hover { background: var(--layer-hover); }
  .hhead { display: flex; justify-content: space-between; gap: 12px; }
  .hhead strong { color: var(--text); font-size: 13px; font-weight: 600; }
  .hhead .num { color: var(--text-3); flex-shrink: 0; }
  .prev {
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hbody { padding: 0 12px 12px; display: flex; flex-direction: column; gap: 10px; }
  .hbody .actions { justify-content: flex-end; }
</style>
