// Navigation partagée (runes Svelte 5 dans un module .svelte.js)
export const nav = $state({ current: "home" });

export const PAGES = [
  { id: "home", label: "Accueil", icon: "Home" },
  { id: "models", label: "Modèles", icon: "Database" },
  { id: "sessions", label: "Sessions", icon: "Radio" },
  { id: "hotkeys", label: "Raccourcis", icon: "Keyboard" },
  { id: "audio", label: "Audio", icon: "Mic" },
  { id: "insertion", label: "Insertion", icon: "TextCursorInput" },
  { id: "sounds", label: "Sons", icon: "Volume2" },
  { id: "history", label: "Historique", icon: "History" },
  { id: "settings", label: "Paramètres", icon: "Settings" },
];
