// Données du site, en un seul endroit.
export const SITE = {
  name: "Flash STT",
  // Version et taille du fichier réellement servi par downloadUrl.
  version: "0.3.1",
  installerSize: "553 Mo",
  // Téléchargement direct depuis Cloudflare R2, servi par le Worker
  // (worker/index.js) sur l'adresse du site, avec reprise possible.
  downloadUrl: "/telecharger/Flash-STT-Setup-x64.exe",
  githubUrl: "https://github.com/Yas246/Flash-STT",
  // Adresse publique du site (aperçus de partage). À ajuster au domaine final.
  url: process.env.NEXT_PUBLIC_SITE_URL ?? "https://flash-stt.bigwabi01.workers.dev",
};

/** Catalogue de l'app (app/src/models.rs), tailles en Mo. */
export const MODELS: { name: string; size: number; note: string; pick?: boolean }[] = [
  { name: "Whisper Turbo allégé", size: 574, note: "Le meilleur choix pour dicter", pick: true },
  { name: "Nemotron 3.5", size: 717, note: "Le plus rapide, il écrit pendant que tu parles" },
  { name: "Whisper Small", size: 466, note: "Très bon en français, même sans carte graphique" },
  { name: "Whisper Tiny", size: 78, note: "Pour essayer en une minute" },
  { name: "Whisper Base", size: 145, note: "Pour un ordinateur modeste" },
  { name: "Whisper Turbo", size: 809, note: "Qualité presque maximale, carte graphique conseillée" },
  { name: "Whisper Medium", size: 1533, note: "Plus précis que Small, plus lent" },
  { name: "Whisper Large", size: 3100, note: "La meilleure qualité, carte graphique fortement conseillée" },
];
