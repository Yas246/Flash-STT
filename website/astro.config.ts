import { defineConfig } from "astro/config";

// Site statique : Cloudflare sert le dossier `out/` tel quel.
export default defineConfig({
  // Adresse publique, pour les aperçus de partage.
  site: process.env.SITE_URL ?? "https://flash-stt.bigwabi01.workers.dev",
  outDir: "./out",
});
