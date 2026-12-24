import { Check, ChevronDown, CodeXml, ServerOff, UserX, WifiOff } from "lucide-react";
import { Gallery } from "@/components/Gallery";
import { HeroDemo } from "@/components/HeroDemo";
import { Reveal } from "@/components/Reveal";
import { MODELS, SITE } from "@/site";

function GitHubMark() {
  return (
    <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" focusable="false">
      <path
        fill="currentColor"
        d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"
      />
    </svg>
  );
}

function DownloadButton({ large = false }: { large?: boolean }) {
  return (
    <a className={`accent-btn${large ? " accent-btn--large" : ""}`} href={SITE.downloadUrl}>
      <span className="accent-btn__label">Télécharger pour Windows</span>
      <span className="accent-btn__meta">
        Version {SITE.version} · {SITE.installerSize}
      </span>
    </a>
  );
}

const SESSION_LINES = [
  { t: "00:00", who: 1, text: "Bonjour à tous, on commence par le point sur le site web." },
  { t: "00:14", who: 2, text: "La maquette est prête, il reste à intégrer les captures." },
  { t: "00:31", who: 3, text: "Pour l'hébergement, on part sur Cloudflare." },
  { t: "00:47", who: 1, text: "Parfait. On valide la version finale jeudi." },
];

const FACTS = [
  { icon: UserX, text: "Aucun compte à créer" },
  { icon: ServerOff, text: "Aucun serveur : le modèle tourne sur ta machine" },
  { icon: WifiOff, text: "Hors ligne, une fois le modèle téléchargé" },
  { icon: CodeXml, text: "Code ouvert sous licence MIT : chacun peut vérifier" },
];

const FAQ = [
  {
    q: "Windows affiche « Windows a protégé votre ordinateur »",
    a: "L'installeur n'est pas encore signé numériquement, Windows le signale par prudence. Clique sur « Informations complémentaires », puis sur « Exécuter quand même ».",
  },
  {
    q: "Je l'ai déjà installé : comment mettre à jour ?",
    a: "Lance simplement le nouvel installeur. Si Flash STT est ouvert, l'installeur propose de le fermer : clique sur OK. Tes réglages, tes modèles et ton historique sont conservés.",
  },
  {
    q: "Quels fichiers audio puis-je transcrire ?",
    a: "Glisse un fichier sur l'accueil de l'app : WAV, MP3, FLAC, OGG ou M4A. Les notes vocales WhatsApp (format Opus) ne sont pas encore prises en charge.",
  },
  {
    q: "Quelles langues sont reconnues ?",
    a: "Le français d'abord, et aussi l'anglais, l'espagnol, l'allemand, l'italien et le portugais, ou la détection automatique de la langue.",
  },
];

const BIGGEST = Math.max(...MODELS.map((m) => m.size));

export default function Home() {
  return (
    <>
      <a className="skip" href="#contenu">
        Aller au contenu
      </a>
      <header className="nav">
        <a className="nav__brand" href="#" aria-label="Flash STT, retour en haut">
          <img src="/logo.png" alt="" width={28} height={28} />
          <span>Flash STT</span>
        </a>
        <nav className="nav__center" aria-label="Sections">
          <ul className="nav__links">
            <li><a href="#comment">Comment ça marche</a></li>
            <li><a href="#sessions">Sessions</a></li>
            <li><a href="#local">Confidentialité</a></li>
            <li><a href="#modeles">Modèles</a></li>
          </ul>
        </nav>
        <div className="nav__actions">
          <a className="icon-btn" href={SITE.githubUrl} aria-label="Le code source sur GitHub">
            <GitHubMark />
          </a>
          <a className="accent-btn accent-btn--small" href="#telecharger">Télécharger</a>
        </div>
      </header>

      <main id="contenu">
        <section className="hero bleed" aria-labelledby="titre">
          <HeroDemo>
            <h1 id="titre" className="hero__title">
              Parle,
              <br />
              ça s&apos;écrit.
            </h1>
            <p className="hero__lead">
              Appuie sur un raccourci, parle : Flash STT écrit ton texte directement dans l&apos;application ouverte. Word, WhatsApp, ton
              navigateur ou VS Code. Tout se passe sur ton PC.
            </p>
            <div className="hero__actions">
              <DownloadButton />
              <a className="link" href={SITE.githubUrl}>
                Gratuit et open source. Voir le code sur GitHub
              </a>
            </div>
            <p className="hero__req">Windows 10 et 11, 64 bits. Carte NVIDIA conseillée, pas obligatoire.</p>
          </HeroDemo>
        </section>

        <section id="comment" className="section" aria-labelledby="comment-titre">
          <h2 id="comment-titre" className="section__title" data-reveal>
            Trois gestes, partout dans Windows
          </h2>
          <ol className="steps" data-reveal>
            <li className="step">
              <div className="step__art" aria-hidden="true">
                <span className="keys keys--static">
                  <kbd>Ctrl</kbd>
                  <kbd>Espace</kbd>
                </span>
              </div>
              <h3 className="step__title">
                <span className="step__n">1</span> Appuie sur le raccourci
              </h3>
              <p>Ctrl + Espace, dans n&apos;importe quelle application. Le raccourci se change dans les réglages.</p>
            </li>
            <li className="step">
              <div className="step__art" aria-hidden="true">
                <span className="overlay overlay--mini is-on">
                  <span className="overlay__row">
                    <span className="overlay__dot" />
                    <span className="overlay__label">Écoute…</span>
                    <span className="waves waves--static">
                      {[30, 55, 80, 45, 100, 65, 35, 85, 50, 70, 40, 90].map((h, i) => (
                        <span key={i} style={{ transform: `scaleY(${h / 100})` }} />
                      ))}
                    </span>
                  </span>
                </span>
              </div>
              <h3 className="step__title">
                <span className="step__n">2</span> Parle normalement
              </h3>
              <p>
                L&apos;overlay t&apos;écoute et montre un aperçu du texte. Appuie de nouveau sur le raccourci pour arrêter, ou choisis dans
                les réglages l&apos;arrêt automatique après un silence. Échap annule.
              </p>
            </li>
            <li className="step">
              <div className="step__art" aria-hidden="true">
                <span className="step__typed">
                  Le texte arrive là où tu écris.<span className="caret" />
                </span>
              </div>
              <h3 className="step__title">
                <span className="step__n">3</span> Le texte s&apos;écrit
              </h3>
              <p>Collé à l&apos;endroit du curseur, accents compris. Il reste aussi dans ton presse-papier, prêt à être recollé.</p>
            </li>
          </ol>
        </section>

        <section id="app" className="section band band--desktop bleed" aria-labelledby="app-titre">
          <div className="band__inner">
          <div className="section__head" data-reveal>
            <h2 id="app-titre" className="section__title">
              L&apos;application, telle qu&apos;elle est
            </h2>
            <p className="section__note">Captures réelles de Flash STT. Les textes affichés sont des exemples.</p>
          </div>
          <div data-reveal>
            <Gallery version={SITE.version} />
          </div>
          </div>
        </section>

        <section id="sessions" className="section split" aria-labelledby="sessions-titre">
          <div className="split__copy" data-reveal>
            <h2 id="sessions-titre" className="section__title">
              Le son du PC, transcrit aussi
            </h2>
            <p>
              Réunion en ligne, cours, vidéo, podcast : le mode Session transcrit ce qui sort de tes haut-parleurs, avec ou sans ton micro. À
              l&apos;arrêt, Flash STT reconnaît jusqu&apos;à 8 intervenants et note le moment de chaque prise de parole.
            </p>
            <ul className="checks">
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Un fichier texte enregistré à chaque session</li>
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Les sessions précédentes se relisent dans l&apos;app</li>
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Une pastille discrète pendant l&apos;enregistrement</li>
            </ul>
          </div>
          <figure className="transcript" data-reveal aria-label="Exemple de transcription d'une session">
            <div className="transcript__head">
              <span>Transcription</span>
              <span className="pill" aria-hidden="true">
                <span className="pill__rec" /> 00:47
              </span>
            </div>
            <ol>
              {SESSION_LINES.map((l) => (
                <li key={l.t} className={`who-${l.who}`}>
                  <span className="transcript__t">[{l.t}]</span>
                  <span className="transcript__who">Intervenant {l.who}</span>
                  <span className="transcript__text">{l.text}</span>
                </li>
              ))}
            </ol>
            <figcaption>Exemple de session à trois intervenants</figcaption>
          </figure>
        </section>

        <section id="local" className="section band band--statement bleed" aria-labelledby="local-titre">
          <div className="band__inner local">
          <h2 id="local-titre" className="local__title" data-reveal>
            Ta voix ne quitte pas ton PC.
          </h2>
          <ul className="facts" data-reveal>
            {FACTS.map(({ icon: Icon, text }) => (
              <li key={text} className="fact">
                <Icon size={22} strokeWidth={1.5} aria-hidden="true" />
                <span>{text}</span>
              </li>
            ))}
          </ul>
          </div>
        </section>

        <section id="modeles" className="section models" aria-labelledby="modeles-titre">
          <div className="models__copy" data-reveal>
            <h2 id="modeles-titre" className="section__title">
              Le modèle qui va avec ton PC
            </h2>
            <p>
              Flash STT fait tourner les modèles Whisper d&apos;OpenAI et Nemotron de NVIDIA directement sur ta machine. Avec une carte NVIDIA
              récente (GTX 16, RTX 20 ou plus), la carte graphique accélère tout. Sinon, le processeur prend le relais.
            </p>
            <p className="models__hint">Chaque barre est à l&apos;échelle de la taille du modèle. Il se télécharge une fois, depuis l&apos;app.</p>
          </div>
          <ul className="rows strips" data-reveal>
            {MODELS.map((m) => (
              <li key={m.name} className={`row strip${m.pick ? " is-pick" : ""}`}>
                <span className="strip__name">
                  {m.name}
                  {m.pick && <span className="badge">Conseillé</span>}
                </span>
                <span className="strip__size">{m.size.toLocaleString("fr-FR")} Mo</span>
                <span className="strip__bar" style={{ width: `${Math.max(1.5, (m.size / BIGGEST) * 100)}%` }} />
                <span className="strip__note">{m.note}</span>
              </li>
            ))}
          </ul>
        </section>

        <section id="voix" className="section split split--media" aria-labelledby="voix-titre">
          <div className="split__copy" data-reveal>
            <h2 id="voix-titre" className="section__title">
              Des modèles qui comprennent notre accent
            </h2>
            <p>
              Les modèles actuels ont surtout appris sur des voix d&apos;ailleurs. Pour qu&apos;ils comprennent mieux nos accents et notre
              vocabulaire, du français de tous les jours aux termes techniques, Flash STT propose une collecte de données volontaire.
            </p>
            <ul className="checks">
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Désactivée par défaut, à activer dans les Paramètres</li>
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Chaque transcription est gardée sur ton PC, l&apos;audio avec son texte</li>
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Rien n&apos;est envoyé : tu exportes un zip et tu choisis de le partager</li>
              <li><Check size={16} strokeWidth={1.5} aria-hidden="true" /> Ces données serviront à affiner Whisper et Nemotron</li>
            </ul>
          </div>
          <figure className="window window--card" data-reveal>
            <div className="window__bar">
              <span className="window__title">
                <img src="/logo.png" width={16} height={16} alt="" />
                <span className="window__name">Flash STT — Paramètres</span>
              </span>
              <span className="caption" aria-hidden="true">
                <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0 5h10" stroke="currentColor" /></svg>
                <svg viewBox="0 0 10 10" width="10" height="10"><rect x="0.5" y="0.5" width="9" height="9" rx="1.5" fill="none" stroke="currentColor" /></svg>
                <svg viewBox="0 0 10 10" width="10" height="10"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" /></svg>
              </span>
            </div>
            <picture>
              <source media="(max-width: 640px)" srcSet="/captures/app/collecte-dark-mobile.webp" />
              <img
                src="/captures/app/collecte-dark.webp"
                alt="Capture de Flash STT : la carte Collecte de données dans les Paramètres"
                width={1728}
                height={499}
                loading="lazy"
              />
            </picture>
          </figure>
        </section>

        <section id="telecharger" className="section band band--desktop bleed download" aria-labelledby="dl-titre">
          <div className="band__inner">
          <div className="download__card" data-reveal>
            <div className="download__main">
              <img src="/logo.png" alt="" width={72} height={72} />
              <h2 id="dl-titre" className="download__title">
                Télécharge Flash STT
              </h2>
              <DownloadButton large />
              <a className="link" href={SITE.githubUrl}>
                Ou récupère-le sur GitHub
              </a>
            </div>
            <dl className="rows needs">
              <div className="row">
                <dt>Système</dt>
                <dd>Windows 10 ou 11, 64 bits</dd>
              </div>
              <div className="row">
                <dt>Espace</dt>
                <dd>{SITE.installerSize} pour l&apos;installeur, plus le modèle choisi (78 Mo à 3,1 Go)</dd>
              </div>
              <div className="row">
                <dt>Carte graphique</dt>
                <dd>NVIDIA conseillée, pas obligatoire</dd>
              </div>
              <div className="row">
                <dt>Internet</dt>
                <dd>Seulement pour télécharger les modèles</dd>
              </div>
            </dl>
          </div>
          <div className="faq">
            {FAQ.map((f) => (
              <details key={f.q} className="expander">
                <summary>
                  {f.q}
                  <ChevronDown size={16} strokeWidth={1.5} aria-hidden="true" />
                </summary>
                <p>{f.a}</p>
              </details>
            ))}
          </div>
          </div>
        </section>
      </main>

      <Reveal />
      <footer className="footer">
        <span className="footer__brand">
          <img src="/logo.png" alt="" width={24} height={24} />
          Flash STT
        </span>
        <span>Logiciel libre sous licence MIT</span>
        <a href={SITE.githubUrl}>GitHub</a>
        <a href="#telecharger">Télécharger</a>
      </footer>
    </>
  );
}
