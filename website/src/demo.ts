import type { Step } from "./scenes";
import { SCENES } from "./scenes";

/** Avant les gestes, on parle : la phrase s'écrit. */
const SPOKEN = -1;
const TITLES = { telegram: "Telegram", notes: "Notes", reglages: "Réglages Système" };
const PLAIN = "Démonstration, plus rapide qu'en vrai. Essaie une autre phrase :";

/** Écrit `text` et ne rejoue l'écriture que s'il a changé. */
function type(slot: HTMLElement, text: string): void {
  if (slot.textContent !== text) {
    slot.textContent = text;
    slot.classList.remove("tape");
    void slot.offsetWidth;
    slot.classList.add("tape");
  }
}

/** Joue les scènes dans l'écran écrit par Demo.astro. */
export function startDemo(root: HTMLElement): void {
  const all = (query: string) => [...root.querySelectorAll<HTMLElement>(query)];
  const one = (query: string): HTMLElement => {
    const found = root.querySelector<HTMLElement>(query);
    if (!found) {
      throw new Error(`Démonstration : ${query} manque`);
    }
    return found;
  };
  const stage = one(".mac");
  const live = one("[data-live]");
  const plays = all("[data-play]");
  const calm = window.matchMedia("(prefers-reduced-motion: reduce)");

  let play = SCENES[0];
  let at = SPOKEN;
  let refused = false;
  let seen = false;
  let timer: number | undefined;

  const step = (): Step | undefined => (refused ? undefined : play.steps[at]);
  const waiting = () => step()?.ask === true;
  const over = () => refused || at >= play.steps.length;

  function drawApps(): void {
    // L'écran est la somme des gestes déjà faits. Un geste qui attend l'accord
    // entoure son bouton mais n'a encore rien changé.
    const mac: Partial<Step> = { front: play.from };
    for (const done of play.steps.slice(0, Math.max(0, at + 1))) {
      Object.assign(mac, done);
    }
    const front = mac.front ?? play.from;
    const draft = mac.draft ?? "";
    const flags = {
      chat: mac.chat === true,
      nochat: mac.chat !== true,
      draft: draft !== "",
      nodraft: draft === "",
      sent: mac.sent === true,
      meeting: mac.draftNote !== true || mac.gone === true,
      brouillon: mac.draftNote === true && mac.gone !== true,
      kept: mac.gone !== true,
      looks: mac.looks === true,
      nolooks: mac.looks !== true,
    };

    one("[data-app]").textContent = TITLES[front];
    for (const w of all("[data-window]")) {
      w.classList.toggle("devant", w.dataset.window === front);
      w.classList.toggle("derriere", w.dataset.window === play.from && front !== play.from);
    }
    for (const [name, on] of Object.entries(flags)) {
      for (const el of all(`[data-if=${name}]`)) {
        el.hidden = !on;
      }
      for (const el of all(`[data-ici=${name}]`)) {
        el.classList.toggle("ici", on);
      }
    }
    type(one("[data-draft]"), draft);
    // « Passe le Mac en mode sombre » part toujours d'un Mac en mode clair.
    const flips = play.steps.some((s) => s.dark === true);
    stage.style.colorScheme = mac.dark === true ? "dark" : flips ? "light" : "";
    one("[data-ici=clair]").classList.toggle("ici", mac.dark !== true);
    one("[data-ici=sombre]").classList.toggle("ici", mac.dark === true);
  }

  /** Le rond, là où l'app agit. */
  function drawRing(): void {
    root.querySelector(".rond")?.remove();
    const spot = step()?.spot;
    if (spot !== undefined) {
      const ring = document.createElement("i");
      ring.className = "rond";
      one(`[data-spot=${spot}]`).append(ring);
    }
  }

  function drawWords(): void {
    type(one("[data-ask]"), play.ask);
    stage.classList.toggle("ecoute", at === SPOKEN);
    stage.classList.toggle("agit", at !== SPOKEN && !over());
    const now = at === SPOKEN ? "Je t'écoute." : (step()?.say ?? play.done);
    one("[data-said]").textContent = refused ? "Arrêté" : now;
    one("[data-choice]").hidden = !waiting();
    one("[data-note]").textContent = refused && play.kept !== undefined ? play.kept : waiting() ? "L'app attend ta réponse." : PLAIN;
  }

  function schedule(): void {
    window.clearTimeout(timer);
    if (!seen || waiting() || over()) {
      return;
    }
    timer = window.setTimeout(() => {
      at += 1;
      draw();
    }, pause());
  }

  function pause(): number {
    if (calm.matches) {
      return 0;
    }
    return at === SPOKEN ? 1700 : 1150;
  }

  function draw(): void {
    drawApps();
    drawRing();
    drawWords();
    schedule();
  }

  function answer(yes: boolean): void {
    // Un lecteur d'écran n'annonce la démonstration que si on s'en sert.
    live.ariaLive = "polite";
    if (yes) {
      at += 1;
    } else {
      refused = true;
    }
    draw();
    // Les boutons s'en vont : le clavier reste dans la démonstration.
    stage.focus({ preventScroll: true });
  }

  for (const [i, button] of plays.entries()) {
    button.addEventListener("click", () => {
      live.ariaLive = "polite";
      play = SCENES[i] ?? SCENES[0];
      at = SPOKEN;
      refused = false;
      one("[data-ask]").textContent = "";
      for (const other of plays) {
        other.ariaPressed = String(other === button);
      }
      draw();
    });
  }
  one("[data-yes]").addEventListener("click", () => answer(true));
  one("[data-no]").addEventListener("click", () => answer(false));
  root.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && waiting()) {
      answer(false);
    }
  });

  // La page arrive avec la question déjà posée, pour qui n'a pas de script.
  // Ici, on reprend au début.
  one("[data-ask]").textContent = "";
  draw();

  new IntersectionObserver(
    (entries) => {
      seen = entries.at(-1)?.isIntersecting === true;
      schedule();
    },
    { threshold: 0.35 },
  ).observe(stage);
}
