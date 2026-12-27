import { defineConfig } from "astro/config";

// Site statique : Cloudflare sert le dossier `out/` tel quel.
export default defineConfig({
  // Adresse officielle, pour les aperçus de partage et les moteurs de recherche.
  // La copie de workers.dev la donne aussi : c'est elle qu'on veut voir partagée.
  site: process.env.SITE_URL ?? "https://flashstt.zecreator.com",
  outDir: "./out",
});
