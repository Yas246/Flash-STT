// Données du site, en un seul endroit.
export const SITE = {
  name: "Flash STT",
  version: "3.1.0",
  installerSize: "553 Mo",
  // Téléchargement direct depuis Cloudflare R2, servi par le Worker
  // (worker/index.js) sur l'adresse du site, avec reprise possible.
  downloadUrl: "/telecharger/Flash-STT-Setup-x64.exe",
  // Le même fichier dans la dernière release GitHub (nom stable).
  githubDownloadUrl: "https://github.com/Yas246/Flash-STT/releases/latest/download/Flash-STT-Setup-x64.exe",
  githubUrl: "https://github.com/Yas246/Flash-STT",
  // Adresse publique du site (aperçus de partage). À ajuster au domaine final.
  url: process.env.NEXT_PUBLIC_SITE_URL ?? "https://flash-stt.bigwabi01.workers.dev",
};

/** Catalogue réel de l'app (src-tauri/src/models.rs), tailles en Mo. */
export const MODELS: { name: string; size: number; note: string; pick?: boolean }[] = [
  { name: "Tiny", size: 78, note: "Pour tester, ou un PC très modeste" },
  { name: "Base", size: 145, note: "Rapide, correct pour un usage simple" },
  { name: "Small", size: 466, note: "Très bon en français, rapide même sans carte graphique" },
  { name: "Large v3 Turbo Q5_0", size: 574, note: "Le meilleur compromis qualité / vitesse", pick: true },
  { name: "Nemotron 3.5 Streaming", size: 717, note: "Le texte s'affiche pendant que tu parles" },
  { name: "Large v3 Turbo", size: 809, note: "Qualité quasi maximale, carte graphique conseillée" },
  { name: "Medium", size: 1533, note: "Plus précis, plus lent" },
  { name: "Large v3", size: 3100, note: "La meilleure qualité Whisper, carte graphique indispensable" },
];
