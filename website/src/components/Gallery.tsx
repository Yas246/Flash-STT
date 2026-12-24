"use client";

import { Database, History, Home, Keyboard, Mic, Moon, Radio, Settings, Sun, TextCursorInput, Volume2 } from "lucide-react";
import { useState } from "react";

// La galerie se parcourt comme l'app : sa barre latérale (redessinée ici)
// change le volet de contenu, capturé tel quel dans l'app. La bascule de
// thème est dans la barre de titre.
const PAGES = [
  { slug: "accueil", label: "Accueil", icon: Home, text: "Le modèle actif, le bouton pour démarrer, la dernière transcription." },
  { slug: "modeles", label: "Modèles", icon: Database, text: "Un catalogue conseillé et la recherche sur Hugging Face." },
  { slug: "sessions", label: "Sessions", icon: Radio, text: "Le son du PC transcrit, chaque intervenant avec le moment où il parle." },
  { slug: "raccourcis", label: "Raccourcis", icon: Keyboard, text: "Transcription, session et pause : chacun son raccourci." },
  { slug: "audio", label: "Audio", icon: Mic, text: "Le micro et la façon de démarrer et d'arrêter l'enregistrement." },
  { slug: "insertion", label: "Insertion", icon: TextCursorInput, text: "Coller le texte, le taper, ou seulement le copier." },
  { slug: "sons", label: "Sons", icon: Volume2, text: "Les sons de début et de fin d'enregistrement, et leur volume." },
  { slug: "historique", label: "Historique", icon: History, text: "Toutes tes transcriptions, à rechercher, copier ou réinsérer." },
  { slug: "parametres", label: "Paramètres", icon: Settings, text: "Langue, thème, démarrage avec Windows, collecte de données." },
];

export function Gallery({ version }: { version: string }) {
  const [current, setCurrent] = useState(0);
  const [light, setLight] = useState(false);
  const page = PAGES[current];
  const theme = light ? "light" : "dark";

  return (
    <figure className="gallery">
      <div className={`window appwin appwin--${theme}`}>
        <div className="window__bar">
          <span className="window__title">
            <img src="/logo.png" width={16} height={16} alt="" />
            <span className="window__name">Flash STT</span>
          </span>
          <span className="appwin__tools">
            <button type="button" className="theme-toggle" aria-pressed={light} onClick={() => setLight((v) => !v)}>
              {light ? <Moon size={14} strokeWidth={1.5} aria-hidden="true" /> : <Sun size={14} strokeWidth={1.5} aria-hidden="true" />}
              {light ? "Thème sombre" : "Thème clair"}
            </button>
            <span className="caption" aria-hidden="true">
              <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0 5h10" stroke="currentColor" /></svg>
              <svg viewBox="0 0 10 10" width="10" height="10"><rect x="0.5" y="0.5" width="9" height="9" rx="1.5" fill="none" stroke="currentColor" /></svg>
              <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" /></svg>
            </span>
          </span>
        </div>
        <div className="appwin__body">
          <nav className="appnav" aria-label="Pages de l'application">
            {PAGES.map(({ slug, label, icon: Icon }, i) => (
              <button
                key={slug}
                type="button"
                aria-current={i === current ? "page" : undefined}
                className={i === current ? "is-on" : undefined}
                onClick={() => setCurrent(i)}
              >
                <Icon size={17} strokeWidth={1.5} aria-hidden="true" />
                {label}
              </button>
            ))}
            <span className="appnav__version">Version {version}</span>
          </nav>
          <picture className="appwin__pane" key={`${page.slug}-${theme}`}>
            <source media="(max-width: 640px)" srcSet={`/captures/app/${page.slug}-${theme}-mobile.webp`} />
            <img
              src={`/captures/app/${page.slug}-${theme}.webp`}
              alt={`Capture de Flash STT ${version}, page ${page.label}, thème ${light ? "clair" : "sombre"}`}
              width={1848}
              height={1480}
            />
          </picture>
        </div>
      </div>
      <figcaption>
        <strong>{page.label}</strong> — {page.text}
      </figcaption>
    </figure>
  );
}
