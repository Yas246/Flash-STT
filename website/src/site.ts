// Données du site, en un seul endroit.
const REPO = "https://github.com/Yas246/Flash-STT";

export const SITE = {
  name: "Flash STT",
  githubUrl: REPO,
  // Version et taille des fichiers réellement servis.
  mac: {
    version: "0.3.1",
    size: "33 Mo",
    url: `${REPO}/releases/download/v0.3.1/Flash-STT-0.3.1-Mac.dmg`,
  },
  // L'installeur Windows en ligne est encore l'ancien : dictée seulement.
  // Servi depuis Cloudflare R2 par worker/index.js.
  windows: { size: "553 Mo", url: "/telecharger/Flash-STT-Setup-x64.exe" },
};

/** Ce qu'on colle pour brancher son agent (voir `bridge::command_for`). */
export const PLUG = 'claude mcp add flash -- "/Applications/Flash STT.app/Contents/MacOS/flash-stt" mcp';
