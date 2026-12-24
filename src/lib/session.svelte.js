// État partagé du mode Session : vit au niveau de l'app (et non de la page)
// pour qu'un changement d'onglet ne perde pas le texte d'une session en cours
// ni la progression du téléchargement du modèle de diarisation.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const session = $state({
  running: false,
  /** Identification des intervenants en cours (après l'arrêt). */
  diarizing: false,
  text: "",
  path: "",
  level: 0,
  error: "",
});

/** Modèle de diarisation (Nemotron 3) : présence, téléchargement, activation. */
export const diar = $state({
  installed: false,
  enabled: false,
  repo: "",
  id: "",
  size_mb: 0,
  /** -1 = pas de téléchargement en cours, sinon 0..100. */
  progress: -1,
  error: "",
});

let started = false;

/**
 * Lecture-modification-écriture des réglages : relit l'état courant avant
 * d'écrire, pour ne jamais écraser un réglage modifié ailleurs.
 * @param {Record<string, unknown>} patch
 */
export async function patchSettings(patch) {
  /** @type {Record<string, unknown>} */
  const s = await invoke("get_settings");
  const next = { ...s, ...patch };
  await invoke("save_settings", { settings: next });
  return next;
}

/** Branche les écouteurs une seule fois (appelé par l'onglet Sessions). */
export function initSession() {
  if (started) return;
  started = true;
  invoke("session_status").then((r) => (session.running = Boolean(r)));
  invoke("diarize_model_info").then((d) => {
    const info = /** @type {{ installed: boolean; repo: string; id: string; size_mb: number }} */ (d);
    Object.assign(diar, info);
  });
  invoke("get_settings").then((s) => {
    diar.enabled = Boolean(/** @type {Record<string, unknown>} */ (s).session_diarize);
  });
  listen("session-state", (e) => {
    session.running = Boolean(e.payload);
    if (session.running) {
      session.text = "";
      session.path = "";
      session.error = "";
    } else {
      session.level = 0;
      session.diarizing = false;
    }
  });
  listen("session-diarizing", (e) => (session.diarizing = Boolean(e.payload)));
  listen("session-error", (e) => (session.error = String(e.payload)));
  listen("session-text", (e) => (session.text = String(e.payload)));
  listen("session-level", (e) => (session.level = Number(e.payload)));
  listen("session-done", (e) => {
    const d = /** @type {{ text: string; path: string }} */ (e.payload);
    session.text = d.text;
    session.path = d.path;
  });
  listen("download-progress", (e) => {
    const p = /** @type {{ id: string; downloaded: number; total: number }} */ (e.payload);
    if (p.id === diar.id && p.total > 0) diar.progress = Math.floor((100 * p.downloaded) / p.total);
  });
  listen("download-done", (e) => {
    if (e.payload !== diar.id) return;
    diar.progress = -1;
    diar.installed = true;
    // Téléchargé depuis l'interrupteur « Identifier les intervenants » :
    // l'intention est claire, on l'active.
    setDiarize(true);
  });
  listen("download-error", (e) => {
    const p = /** @type {{ id: string; error: string }} */ (e.payload);
    if (p.id !== diar.id) return;
    diar.progress = -1;
    if (p.error !== "paused") diar.error = `Téléchargement impossible : ${p.error}`;
  });
}

export async function downloadDiarModel() {
  diar.error = "";
  diar.progress = 0;
  try {
    await invoke("download_model", { repo: diar.repo, id: diar.id });
  } catch (err) {
    diar.progress = -1;
    diar.error = String(err);
  }
}

/** @param {boolean} on */
export async function setDiarize(on) {
  diar.enabled = on;
  try {
    await patchSettings({ session_diarize: on });
  } catch (err) {
    diar.enabled = !on;
    diar.error = String(err);
  }
}

export async function toggleSession() {
  session.error = "";
  try {
    await invoke("session_toggle");
  } catch (err) {
    session.error = String(err);
  }
}
