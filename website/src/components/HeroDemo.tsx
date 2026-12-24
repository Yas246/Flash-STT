"use client";

import { CodeXml, FileText, Folder, Globe, MessageCircle, Search, Volume2, Wifi, type LucideIcon } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";

// Démonstration animée (contenu de démonstration, signalé comme tel) sur un
// bureau Windows 11 : le raccourci, l'overlay de l'app qui écoute avec son
// aperçu, l'icône de la zone de notification qui passe à l'enregistrement,
// puis la phrase tapée mot à mot dans l'application ouverte.
const SCENES: { app: string; icon: LucideIcon; file: string; before: string; text: string }[] = [
  {
    app: "Word",
    icon: FileText,
    file: "Compte rendu de réunion",
    before: "Compte rendu du lundi 22 décembre",
    text: "Bonjour à tous, la réunion de demain est décalée à quinze heures.",
  },
  {
    app: "WhatsApp",
    icon: MessageCircle,
    file: "Équipe projet",
    before: "Aïcha : le client a validé la maquette.",
    text: "N'oublie pas d'envoyer le devis au client de Porto-Novo avant vendredi.",
  },
  {
    app: "VS Code",
    icon: CodeXml,
    file: "Message de commit",
    before: "feat(site) : nouvelle page d'accueil",
    text: "Passe la page d'accueil en Next.js et ajoute le déploiement sur Cloudflare.",
  },
];

type Phase = "idle" | "press" | "listen" | "transcribe" | "insert" | "hold";

const WAVE_BARS = 22;

function CaptionButtons() {
  return (
    <span className="caption" aria-hidden="true">
      <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0 5h10" stroke="currentColor" /></svg>
      <svg viewBox="0 0 10 10" width="10" height="10"><rect x="0.5" y="0.5" width="9" height="9" rx="1.5" fill="none" stroke="currentColor" /></svg>
      <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" /></svg>
    </span>
  );
}

export function HeroDemo({ children }: { children: ReactNode }) {
  const [sceneIndex, setSceneIndex] = useState(0);
  const [phase, setPhase] = useState<Phase>("idle");
  const [heard, setHeard] = useState(0);
  const [typed, setTyped] = useState(0);
  const [still, setStill] = useState(false);

  const scene = SCENES[sceneIndex];
  const words = useMemo(() => scene.text.split(" "), [scene]);

  // Mouvement réduit : la scène finale, immobile.
  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const apply = () => setStill(mq.matches);
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, []);

  useEffect(() => {
    if (still) {
      setPhase("hold");
      setHeard(words.length);
      setTyped(words.length);
      return;
    }
    const timers: ReturnType<typeof setTimeout>[] = [];
    let t = 0;
    const at = (delay: number, fn: () => void) => {
      t += delay;
      timers.push(setTimeout(fn, t));
    };
    setPhase("idle");
    setHeard(0);
    setTyped(0);
    at(800, () => setPhase("press"));
    at(500, () => setPhase("listen"));
    words.forEach((_, i) => at(i === 0 ? 450 : 230, () => setHeard(i + 1)));
    at(650, () => setPhase("transcribe"));
    at(850, () => setPhase("insert"));
    words.forEach((_, i) => at(i === 0 ? 120 : 70, () => setTyped(i + 1)));
    at(500, () => setPhase("hold"));
    at(2800, () => setSceneIndex((n) => (n + 1) % SCENES.length));
    return () => timers.forEach(clearTimeout);
  }, [words, still]);

  const overlayOn = phase === "listen" || phase === "transcribe";
  const recording = phase === "press" || phase === "listen";

  return (
    <div className="desktop">
      <div className="desktop__copy">{children}</div>

      <div
        className="desktop__stage"
        role="img"
        aria-label="Démonstration : on appuie sur Ctrl + Espace, on parle, et la phrase s'écrit dans l'application ouverte, ici Word, WhatsApp ou VS Code."
      >
        <div className={`keys${recording ? " is-down" : ""}`} aria-hidden="true">
          <kbd>Ctrl</kbd>
          <kbd>Espace</kbd>
        </div>

        <div className="window demo-window" aria-hidden="true">
          <div className="window__bar">
            <span className="window__title">
              <span className="window__name">
                {scene.file} - {scene.app}
              </span>
            </span>
            <CaptionButtons />
          </div>
          <div className="demo-window__body">
            <p className="demo-window__before">{scene.before}</p>
            <p className="demo-window__text">
              {words.slice(0, typed).map((w, i) => (
                <span className="typed" key={`${sceneIndex}-${i}`}>
                  {w}{" "}
                </span>
              ))}
              <span className="caret" />
            </p>
          </div>
        </div>
      </div>

      <div className={`overlay overlay--system${overlayOn ? " is-on" : ""}${phase === "transcribe" ? " is-busy" : ""}`} aria-hidden="true">
          <div className="overlay__row">
            <span className="overlay__dot" />
            <span className="overlay__label">{phase === "transcribe" ? "Transcription…" : "Écoute…"}</span>
            <span className={`waves${phase === "listen" ? " is-live" : ""}`}>
              {Array.from({ length: WAVE_BARS }, (_, i) => (
                <span key={i} style={{ animationDelay: `${(i * 137) % 900}ms`, animationDuration: `${620 + ((i * 89) % 420)}ms` }} />
              ))}
            </span>
          </div>
          <p className="overlay__preview">{words.slice(0, heard).join(" ")}</p>
      </div>

      <div className="taskbar" aria-hidden="true">
        <span className="taskbar__apps">
          <span className="taskbar__app taskbar__start">
            <svg viewBox="0 0 16 16" width="17" height="17">
              <rect x="1" y="1" width="6.4" height="6.4" rx="1.2" />
              <rect x="8.6" y="1" width="6.4" height="6.4" rx="1.2" />
              <rect x="1" y="8.6" width="6.4" height="6.4" rx="1.2" />
              <rect x="8.6" y="8.6" width="6.4" height="6.4" rx="1.2" />
            </svg>
          </span>
          <span className="taskbar__app"><Search size={18} strokeWidth={1.5} /></span>
          <span className="taskbar__app"><Folder size={18} strokeWidth={1.5} /></span>
          <span className="taskbar__app"><Globe size={18} strokeWidth={1.5} /></span>
          {SCENES.map((s) => (
            <span key={s.app} className={`taskbar__app${s.app === scene.app ? " is-open" : ""}`}>
              <s.icon size={18} strokeWidth={1.5} />
            </span>
          ))}
        </span>
        <span className="taskbar__tray">
          <img src={recording || overlayOn ? "/tray-rec.png" : "/tray-normal.png"} width={18} height={18} alt="" />
          <Wifi size={16} strokeWidth={1.5} />
          <Volume2 size={16} strokeWidth={1.5} />
          <span className="taskbar__clock">
            10:30
            <br />
            24/12/2026
          </span>
        </span>
      </div>

      <p className="demo-tag">Démonstration animée</p>
    </div>
  );
}
