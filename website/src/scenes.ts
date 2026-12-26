// Ce que joue la démonstration : une demande, puis les gestes de l'app.

export type App = "telegram" | "notes";
export type Spot = "paul" | "champ" | "envoyer" | "nouvelle" | "feuille" | "brouillon" | "supprimer";

/** Un geste : ce que dit la bande, ce qui est entouré, ce qui a changé. */
export type Step = { say: string; ask?: boolean; spot?: Spot; front?: App; chat?: "paul"; draft?: string; sent?: boolean; note?: "neuve" | "brouillon"; text?: string; gone?: boolean };
export type Scene = { ask: string; voice: ReadonlyArray<number>; steps: ReadonlyArray<Step>; done: string };

export const REPLY = "J'arrive dans dix minutes.";
const TODO = "Appeler le plombier demain";

// Les phrases de la bande sont celles de l'app (app/src/pilot/mod.rs).
export const SCENES: readonly [Scene, ...Array<Scene>] = [
  {
    ask: "Réponds à Paul que j'arrive dans dix minutes",
    voice: [0.5, 0.9, 0, 0.3, 0.7, 0.4, 0, 0.8, 0.5, 0.9, 0, 0.4, 0.7],
    steps: [
      { say: "Je regarde l'écran" },
      { say: "J'ouvre Telegram", front: "telegram" },
      { say: "Je clique sur « Paul »", spot: "paul", chat: "paul" },
      { say: `J'écris « ${REPLY} »`, spot: "champ", draft: REPLY },
      { say: "Cliquer sur « Envoyer » ?", ask: true, spot: "envoyer" },
      { say: "Je clique sur « Envoyer »", draft: "", sent: true },
    ],
    done: "C'est envoyé à Paul.",
  },
  {
    ask: "Note d'appeler le plombier demain",
    voice: [0.6, 0.3, 0, 0.8, 0.5, 0, 0.4, 0.9, 0.3, 0, 0.7, 0.4],
    steps: [
      { say: "Je regarde l'écran" },
      { say: "J'ouvre Notes", front: "notes" },
      { say: "Je clique sur « Nouvelle note »", spot: "nouvelle", note: "neuve", text: "" },
      { say: `J'écris « ${TODO} »`, spot: "feuille", text: TODO },
    ],
    done: "La note est écrite.",
  },
  {
    ask: "Supprime la note Brouillon",
    voice: [0.7, 0.4, 0, 0.3, 0.8, 0, 0.9, 0.5],
    steps: [
      { say: "Je regarde l'écran" },
      { say: "J'ouvre Notes", front: "notes" },
      { say: "Je clique sur « Brouillon »", spot: "brouillon", note: "brouillon" },
      { say: "Cliquer sur « Supprimer » ?", ask: true, spot: "supprimer" },
      { say: "Je clique sur « Supprimer »", gone: true },
    ],
    done: "La note Brouillon est supprimée.",
  },
];
