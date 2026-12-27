// Ce que joue la démonstration : une phrase, puis les gestes de l'app.
// Les trois demandes sont proches de celles qu'on essaie sur l'app (app/src/pilot/trial.rs).

export type App = "telegram" | "notes" | "reglages";
export type Spot = "paul" | "champ" | "envoyer" | "brouillon" | "supprimer" | "apparence" | "sombre";

/** Un geste : ce que dit la bande, ce qui est entouré, ce qui a changé. */
export type Step = { say: string; ask?: boolean; spot?: Spot; front?: App; chat?: boolean; draft?: string; sent?: boolean; draftNote?: boolean; gone?: boolean; looks?: boolean; dark?: boolean };
export type Scene = {
  ask: string;
  /** L'app qu'on avait devant soi avant de parler. */
  from: App;
  steps: ReadonlyArray<Step>;
  done: string;
  /** Ce qu'on lit si on refuse. */
  kept?: string;
};

export const REPLY = "J'arrive.";
/** La fin de toute question dans la bande (`host.rs`, `PilotEvent::Confirm`). */
export const HOW = "Ctrl\u00a0+\u00a0Maj\u00a0+\u00a0A pour accepter, Échap pour refuser.";

// Les phrases de la bande sont celles de l'app (app/src/pilot/mod.rs).
export const SCENES: readonly [Scene, ...Array<Scene>] = [
  {
    ask: "Réponds à Paul que j'arrive",
    from: "notes",
    steps: [
      { say: "J'ouvre Telegram", front: "telegram" },
      { say: "Je clique sur « Paul »", spot: "paul", chat: true },
      { say: `J'écris « ${REPLY} »`, spot: "champ", draft: REPLY },
      { say: `Cliquer sur « Envoyer » ? ${HOW}`, ask: true, spot: "envoyer" },
      { say: "Je clique sur « Envoyer »", draft: "", sent: true },
    ],
    done: "C'est envoyé à Paul.",
    kept: "Le message n'est pas parti.",
  },
  {
    ask: "Passe le Mac en mode sombre",
    from: "notes",
    steps: [
      { say: "J'ouvre Réglages Système", front: "reglages" },
      { say: "Je clique sur « Apparence »", spot: "apparence", looks: true },
      { say: "Je clique sur « Sombre »", spot: "sombre", dark: true },
    ],
    done: "Le Mac est en mode sombre.",
  },
  {
    ask: "Supprime la note Brouillon",
    from: "telegram",
    steps: [
      { say: "J'ouvre Notes", front: "notes" },
      { say: "Je clique sur « Brouillon »", spot: "brouillon", draftNote: true },
      { say: `Cliquer sur « Supprimer » ? ${HOW}`, ask: true, spot: "supprimer" },
      { say: "Je clique sur « Supprimer »", gone: true },
    ],
    done: "La note Brouillon est supprimée.",
    kept: "La note est toujours là.",
  },
];
