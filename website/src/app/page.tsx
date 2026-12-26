import { Dictee } from "@/components/Dictee";
import { Gallery } from "@/components/Gallery";
import { Loops } from "@/components/Loops";
import { Sommaire } from "@/components/Sommaire";
import { MODELS, SITE } from "@/site";

function Download() {
  return (
    <a className="ink" href={SITE.downloadUrl}>
      Télécharger pour Windows
    </a>
  );
}

const KEYS = [
  { keys: ["Ctrl", "Espace"], what: "Commence à écouter. Le même raccourci écrit le texte." },
  { keys: ["Échap"], what: "Jette ce que tu viens de dire. Rien n'est écrit." },
  { keys: ["Ctrl", "Maj", "Espace"], what: "Ouvre une session, pour une réunion ou un cours entier." },
  { keys: ["Ctrl", "Maj", "P"], what: "Suspend l'app et rend la mémoire à ton ordinateur." },
];

const SESSION = [
  { at: "00:00", who: 1, text: "Bonjour à tous, on commence par le point sur le site web." },
  { at: "00:14", who: 2, text: "La maquette est prête, il reste à intégrer les captures." },
  { at: "00:31", who: 3, text: "Pour l'hébergement, on part sur Cloudflare." },
  { at: "00:47", who: 1, text: "Parfait. On valide la version finale jeudi." },
];

const FACTS = [
  { what: "Aucun compte", why: "Tu installes, tu parles." },
  { what: "Aucun serveur", why: "Le modèle tourne sur ta machine." },
  { what: "Hors ligne", why: "Internet ne sert qu'à télécharger le modèle." },
  { what: "Code ouvert", why: "Licence MIT : chacun peut vérifier." },
];

const FAQ = [
  {
    q: "Windows affiche « Windows a protégé votre ordinateur »",
    a: "L'installeur n'est pas encore signé numériquement, Windows le signale par prudence. Clique sur « Informations complémentaires », puis sur « Exécuter quand même ».",
  },
  {
    q: "Je l'ai déjà installé : comment mettre à jour ?",
    a: "Lance le nouvel installeur. Si Flash STT est ouvert, il propose de le fermer : clique sur OK. Tes réglages, tes modèles et ton historique sont conservés.",
  },
  {
    q: "Quels fichiers audio puis-je transcrire ?",
    a: "Dépose un fichier WAV, MP3, FLAC, OGG ou M4A sur l'accueil de l'app. Les notes vocales WhatsApp (format Opus) ne sont pas encore prises en charge.",
  },
  {
    q: "Quelles langues sont reconnues ?",
    a: "Le français d'abord, et aussi l'anglais, l'espagnol, l'allemand, l'italien et le portugais, ou la détection automatique.",
  },
];

const BIGGEST = Math.max(...MODELS.map((m) => m.size));
const size = (mb: number) => (mb < 1000 ? `${mb} Mo` : `${(mb / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Go`);

export default function Home() {
  return (
    <>
      <a className="skip" href="#contenu">
        Aller au contenu
      </a>
      <header className="marge">
        <a className="marge__brand" href="#dictee">
          Flash STT
        </a>
        <Sommaire />
        <a className="marge__code" href={SITE.githubUrl}>
          Code source
        </a>
      </header>

      <main id="contenu">
        <section id="dictee" className="une">
          <div className="une__page">
            <h1>Tu parles, ça s&apos;écrit.</h1>
            <Dictee />
          </div>
          <div className="une__under">
            <p className="lead">
              Appuie sur un raccourci, parle, et ton texte arrive dans l&apos;application ouverte : Word, WhatsApp, ton navigateur ou VS
              Code. Pour tous ceux qui écrivent en français à longueur de journée et tapent moins vite qu&apos;ils ne pensent.
            </p>
            <div className="une__get">
              <Download />
              <p className="fine">
                Gratuit. Windows 10 et 11, version {SITE.version}, {SITE.installerSize}
              </p>
            </div>
          </div>
        </section>

        <section id="partout" className="part">
          <h2>Partout où tu écris</h2>
          <p className="lead">
            Une bande de cahier se pose en bas de l&apos;écran le temps que tu parles. Elle ne prend ni le clavier ni la souris : tu restes
            dans ton application, et le texte y arrive tout seul.
          </p>
          <figure className="desk" aria-label="Trois exemples : le même geste dans WhatsApp, dans Word et dans VS Code">
            <div className="bande" aria-hidden="true">
              <p>
                de vendredi, on passe <Loops levels={[0.4, 0.9, 0.3, 0.7, 0, 0.3, 0.8, 0.4, 0, 0.6, 0.95]} />
                <span className="caret" />
              </p>
            </div>
            <div className="apps" aria-hidden="true">
              <div className="ecran ecran--chat">
                <span>WhatsApp</span>
                <p className="recu">Tu livres toujours vendredi ?</p>
                <p className="envoi">Oui, on passe à 14 h. Préviens le gardien pour la barrière.</p>
              </div>
              <div className="ecran ecran--doc">
                <span>Word</span>
                <p>
                  <strong>Compte rendu</strong>
                </p>
                <p>
                  Le client valide la maquette. Il demande que le bouton de paiement soit visible sans défiler.
                  <i />
                </p>
              </div>
              <div className="ecran ecran--code">
                <span>VS Code</span>
                <p>
                  git commit -m &quot;corrige les accents dans l&apos;export CSV&quot;
                  <i />
                </p>
              </div>
            </div>
          </figure>
          <dl className="touches">
            {KEYS.map((k) => (
              <div key={k.keys.join()}>
                <dt>
                  {k.keys.map((key) => (
                    <kbd key={key}>{key}</kbd>
                  ))}
                </dt>
                <dd>{k.what}</dd>
              </div>
            ))}
          </dl>
        </section>

        <section id="app" className="part">
          <h2>Un cahier le jour, une ardoise la nuit</h2>
          <p className="lead">Ouvre l&apos;app quand tu veux relire, recopier ou régler. Le reste du temps, elle attend près de l&apos;horloge.</p>
          <Gallery />
        </section>

        <section id="sessions" className="part">
          <h2>Les réunions aussi</h2>
          <p className="lead">
            Une session transcrit ce qui sort de tes haut-parleurs, avec ou sans ton micro : appel, cours, vidéo, podcast. À la fin, Flash
            STT sépare jusqu&apos;à 8 voix et note l&apos;heure de chaque prise de parole.
          </p>
          <figure>
            <ol className="copie">
              {SESSION.map((l) => (
                <li key={l.at} className={`voix-${l.who}`}>
                  <span className="copie__who">Voix {l.who}</span>
                  <time>{l.at}</time>
                  <p>{l.text}</p>
                </li>
              ))}
            </ol>
            <figcaption className="fine">Exemple. Chaque session est gardée dans un fichier texte sur ton PC.</figcaption>
          </figure>
        </section>

        <section id="prive" className="part">
          <div className="ardoise">
            <h2>Ta voix ne quitte pas ton ordinateur.</h2>
            <dl>
              {FACTS.map((f) => (
                <div key={f.what}>
                  <dt>{f.what}</dt>
                  <dd>{f.why}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>

        <section id="modeles" className="part">
          <h2>Tu choisis qui écrit</h2>
          <p className="lead">
            Aucun modèle n&apos;est imposé : l&apos;app t&apos;en propose au premier lancement, tu télécharges celui qui va à ton
            ordinateur et tu en changes quand tu veux. Une carte NVIDIA accélère tout ; sans elle, le processeur prend le relais.
          </p>
          <ul className="modeles">
            {MODELS.map((m) => (
              <li key={m.name}>
                <span className="modeles__name">{m.pick === true ? <mark>{m.name}</mark> : m.name}</span>
                <span className="modeles__note">{m.note}</span>
                <span className="modeles__size">{size(m.size)}</span>
                <span className="modeles__bar" style={{ width: `${(m.size / BIGGEST) * 100}%` }} />
              </li>
            ))}
          </ul>
          <p className="fine">Surligné, le modèle conseillé. Chaque trait est à l&apos;échelle du téléchargement. Tout autre modèle Whisper se cherche sur Hugging Face depuis l&apos;app.</p>
          <div className="buvard">
            <h3>Aide-le à comprendre notre accent</h3>
            <p>
              Les modèles ont surtout appris sur des voix d&apos;ailleurs. Si tu l&apos;actives dans les réglages, Flash STT garde tes
              dictées et leur texte sur ton PC. Rien n&apos;est envoyé : tu exportes un zip et tu décides de le partager.
            </p>
          </div>
        </section>

        <section id="telecharger" className="part">
          <h2>À toi d&apos;écrire</h2>
          <div className="prendre">
            <div className="une__get">
              <Download />
              <p className="fine">
                Version {SITE.version}, {SITE.installerSize}, plus le modèle que tu choisis. Windows 10 ou 11, 64 bits. Carte NVIDIA
                conseillée, pas obligatoire.
              </p>
              <a href={SITE.githubUrl}>Voir le code sur GitHub</a>
            </div>
            <div className="faq">
              {FAQ.map((f) => (
                <details key={f.q}>
                  <summary>{f.q}</summary>
                  <p>{f.a}</p>
                </details>
              ))}
            </div>
          </div>
        </section>
      </main>
      <footer>Flash STT est un logiciel libre, sous licence MIT.</footer>
    </>
  );
}
