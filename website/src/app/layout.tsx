import type { Metadata, Viewport } from "next";
import { Open_Sans } from "next/font/google";
import { SITE } from "@/site";
import "./globals.css";

// La police de l'app est Segoe UI Variable, présente sur Windows. Open Sans
// (même dessinateur) ne sert que de repli, sur les autres systèmes.
const fallback = Open_Sans({
  subsets: ["latin", "latin-ext"],
  variable: "--font-fallback",
  display: "swap",
});

const description =
  "Appuie sur un raccourci, parle : Flash STT écrit ton texte dans l'application ouverte. Transcription vocale 100 % locale pour Windows, gratuite et open source.";

export const metadata: Metadata = {
  metadataBase: new URL(SITE.url),
  title: "Flash STT : ta voix devient texte, sur ton PC",
  description,
  openGraph: {
    title: "Flash STT : ta voix devient texte, sur ton PC",
    description,
    type: "website",
    locale: "fr_FR",
    images: [{ url: "/captures/accueil-dark.webp", width: 2240, height: 1480, alt: "L'écran d'accueil de Flash STT" }],
  },
  icons: { icon: "/logo.png", apple: "/logo.png" },
};

export const viewport: Viewport = {
  themeColor: "#1b1b1f",
  colorScheme: "dark",
};

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="fr" className={fallback.variable}>
      <body>{children}</body>
    </html>
  );
}
