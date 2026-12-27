// Données du site, en un seul endroit.
const REPO = "https://github.com/Yas246/Flash-STT";

export const SITE = {
  githubUrl: REPO,
  // Version et taille des fichiers réellement servis.
  mac: {
    version: "0.3.1",
    size: "33 Mo",
    url: `${REPO}/releases/download/v0.3.1/Flash-STT-0.3.1-Mac.dmg`,
    /**
     * Le moteur (llama.cpp) est-il livré dans l'app servie ? À passer à `true` en
     * publiant la version qui l'a : l'étape du Terminal disparaît de la page.
     */
    engineIncluded: false,
  },
  // L'installeur Windows en ligne est encore l'ancien : dictée seulement.
  // Servi depuis Cloudflare R2 par worker/index.js.
  windows: { size: "553 Mo", url: "/telecharger/Flash-STT-Setup-x64.exe" },
};
