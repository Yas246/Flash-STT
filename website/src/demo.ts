import type { Step } from "./scenes";
import { SCENES } from "./scenes";

/** Avant les gestes, on parle : des boucles, puis les mots. */
const SPOKEN = -2;
const HEARD = -1;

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

  let scene = 0;
  let play = SCENES[0];
  let at = SPOKEN;
  let refused = false;
  let seen = false;
  let timer: number | undefined;

  const steps = () => play.steps;
  const step = (): Step | undefined => (refused ? undefined : steps()[at]);
  const waiting = () => step()?.ask === true;
  const over = () => refused || at >= steps().length;

  function drawApps(): void {
    // L'écran est la somme des gestes déjà faits. Un geste qui attend l'accord
    // entoure son bouton mais n'a encore rien changé.
    const mac: Partial<Step> = { front: scene === 0 ? "notes" : "telegram" };
    for (const done of steps().slice(0, Math.max(0, at + 1))) {
      Object.assign(mac, done);
    }
    const note = mac.gone === true ? "reunion" : (mac.note ?? "reunion");
    const chat = mac.chat === "paul";
    const draft = mac.draft ?? "";
    const text = mac.text ?? "";

    one("[data-app]").textContent = mac.front === "notes" ? "Notes" : "Telegram";
    for (const w of all("[data-window]")) {
      w.classList.toggle("devant", w.dataset.window === mac.front);
    }
    for (const el of all("[data-view]")) {
      el.hidden = (el.dataset.view === "chat") !== chat;
    }
    for (const el of all("[data-note]")) {
      el.hidden = el.dataset.note !== note;
    }
    one("[data-spot=paul]").classList.toggle("ici", chat);
    one("[data-sent]").hidden = mac.sent !== true;
    one("[data-empty]").hidden = draft !== "";
    one("[data-draft]").hidden = draft === "";
    type(one("[data-draft]"), draft);

    one("[data-new]").hidden = note !== "neuve";
    one("[data-new] b").textContent = text || "Nouvelle note";
    type(one("[data-text]"), text);
    one("[data-meeting]").classList.toggle("ici", note === "reunion");
    one("[data-spot=brouillon]").classList.toggle("ici", note === "brouillon");
    one("[data-spot=brouillon]").hidden = mac.gone === true;
  }

  /** Le rond rouge, là où l'app agit. */
  function drawRing(): void {
    root.querySelector(".rond")?.remove();
    const spot = step()?.spot;
    if (spot !== undefined) {
      const ring = document.createElement("i");
      ring.className = "rond";
      one(`[data-spot=${spot}]`).append(ring);
    }
  }

  function drawBand(): void {
    for (const [i, voice] of all("[data-voice]").entries()) {
      voice.hidden = at !== SPOKEN || i !== scene;
    }
    const heard = one("[data-heard]");
    heard.hidden = at !== HEARD;
    heard.textContent = play.ask;
    const said = one("[data-said]");
    said.hidden = at < 0;
    if (refused) {
      said.textContent = "Arrêté. Rien n'est parti, rien n'est supprimé.";
    } else {
      said.textContent = step()?.say ?? play.done;
    }
    one("[data-choice]").hidden = !waiting();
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
    if (at < 0) {
      return at === SPOKEN ? 1300 : 1500;
    }
    const now = step();
    return now?.draft || now?.text ? 1700 : 1250;
  }

  function draw(): void {
    drawApps();
    drawRing();
    drawBand();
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
      scene = i;
      play = SCENES[i] ?? SCENES[0];
      at = SPOKEN;
      refused = false;
      for (const other of plays) {
        other.ariaPressed = String(other === button);
      }
      draw();
    });
  }
  one("[data-yes]").addEventListener("click", () => answer(true));
  one("[data-no]").addEventListener("click", () => answer(false));
  stage.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && waiting()) {
      answer(false);
    }
  });

  new IntersectionObserver(
    (entries) => {
      seen = entries.at(-1)?.isIntersecting === true;
      schedule();
    },
    { threshold: 0.35 },
  ).observe(stage);
}
