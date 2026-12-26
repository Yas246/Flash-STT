import type { Metadata, Viewport } from "next";
import { Andika, Playwrite_FR_Moderne } from "next/font/google";
import { SITE } from "@/site";
import "./globals.css";

// Les deux polices de l'app : l'écriture cursive des écoles françaises pour ce
// qui est dicté, Andika (dessinée pour apprendre à lire) pour le reste.
const cursive = Playwrite_FR_Moderne({ variable: "--font-cursive", display: "swap" });
const reading = Andika({ weight: ["400", "700"], subsets: ["latin", "latin-ext"], variable: "--font-reading", display: "swap" });

const title = "Flash STT : tu parles, ça s'écrit";
const description =
  "Appuie sur un raccourci, parle : Flash STT écrit ton texte dans l'application ouverte. Dictée vocale en français, sur ton ordinateur, gratuite et open source.";

export const metadata: Metadata = {
  metadataBase: new URL(SITE.url),
  title,
  description,
  openGraph: {
    title,
    description,
    type: "website",
    locale: "fr_FR",
    images: [{ url: "/partage.png", width: 1200, height: 630, alt: "Une page de cahier où la voix devient du texte" }],
  },
  icons: { icon: "/logo.png", apple: "/logo.png" },
};

export const viewport: Viewport = { themeColor: "#fdfdfe", colorScheme: "light" };

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="fr" className={`${cursive.variable} ${reading.variable}`}>
      <body>{children}</body>
    </html>
  );
}
