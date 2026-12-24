<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import Sidebar from "./Sidebar.svelte";
  import { nav, PAGES } from "./pages.svelte.js";
  import Home from "./pages/home.svelte";
  import Models from "./pages/models.svelte";
  import Hotkeys from "./pages/hotkeys.svelte";
  import AudioPage from "./pages/audio.svelte";
  import Insertion from "./pages/insertion.svelte";
  import Sounds from "./pages/sounds.svelte";
  import History from "./pages/history.svelte";
  import SettingsPage from "./pages/settings.svelte";
  import Sessions from "./pages/sessions.svelte";

  const map: Record<string, any> = {
    home: Home, sessions: Sessions, models: Models, hotkeys: Hotkeys, audio: AudioPage,
    insertion: Insertion, sounds: Sounds, history: History,
    settings: SettingsPage,
  };

  const page = $derived({ Component: map[nav.current] ?? Home });
  const title = $derived(PAGES.find((p) => p.id === nav.current)?.label ?? "");

  // Dictée/session refusée faute de modèle : le backend ouvre la fenêtre,
  // on affiche la page Modèles (bandeau explicatif en haut).
  $effect(() => {
    const un = listen("model-missing", () => (nav.current = "models"));
    return () => void un.then((f) => f());
  });

  $effect(() => {
    // Thème au BOOT : synchronise la fenêtre native puis le CSS, avant tout rendu ambigu.
    invoke<{ theme: string; accent: string }>("get_settings").then((s) => {
      invoke("set_window_theme", { theme: s.theme }).finally(() => {
        document.documentElement.dataset.theme = s.theme;
      });
    });
  });
</script>

<div class="app">
  <Sidebar />
  <main class="content">
    <h1 class="page-title">{title}</h1>
    <section class="page-body">
      <page.Component />
    </section>
  </main>
</div>

<style>
  /* Hauteur verrouillée : seul le contenu défile, la sidebar reste en place. */
  .app { display: flex; height: 100vh; }
  .content {
    flex: 1;
    padding: 24px 40px 40px;
    overflow-y: auto;
    height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .page-title {
    width: 100%;
    max-width: 860px;
    margin: 4px 0 18px;
    font-family: "Segoe UI Variable Display", "Segoe UI", sans-serif;
    font-size: 20px;
    font-weight: 600;
  }
  .page-body {
    width: 100%;
    max-width: 860px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
</style>
