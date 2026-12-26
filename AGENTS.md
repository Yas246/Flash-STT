# Flash STT, pour qui modifie le code

`app/` est l'application (Rust, Rune), `website/` la page de présentation
(Next.js, export statique). L'interface et le site parlent français, tutoient,
et n'utilisent pas de tiret cadratin.

## Décisions

- **Rune, pas Tauri** (2026-12-26). L'interface est native, sans webview ni
  JavaScript. La révision de Rune est fixée dans `app/Cargo.toml`.
- **Aucun modèle dans le binaire ni dans l'installeur** (2026-12-26). La
  personne télécharge le sien, pour qu'on puisse en proposer plusieurs. Le
  premier lancement montre `models::SUGGESTED`, le conseillé en tête.
- **Le cahier d'écolier** (2026-12-26), aujourd'hui une des trois apparences. Le premier essai, sombre avec une barre
  latérale et un accent vif, a été refusé : trop vu. Le jour, une page Seyès,
  la marge rouge et l'encre ; la nuit, l'ardoise et la craie. La voix s'écrit en
  boucles, puis les mots les remplacent. Pas de lueur, pas de dégradé, pas de
  cartes empilées. TerpPilot est la référence à dépasser, pas à copier.
- **Dans Cahier, la cursive est réservée** à ce qui est dicté, à la date et aux titres.
  Andika sert à tout le reste. Le texte cursif repose toujours sur une ligne
  (`theme::baseline`, et 2,916 interlignes dans `globals.css`).
- **La bande par-dessus les apps** laisse passer les clics et ne prend jamais
  le clavier. Elle ne se déplace donc pas à la souris : six places au choix.
- **Le texte est prêt à l'arrêt** (2026-12-26). `app/src/ahead.rs` transcrit à
  chaque pause pendant qu'on parle ; l'arrêt ne lit que ce qui manque. Un mot dit
  après la dernière pause fait toujours tout relire : la vitesse ne coûte jamais
  un mot. N'ajoute pas d'attente fixe entre l'arrêt et l'insertion.
- **« Ouvre Spotify » ouvre l'app** (2026-12-26). `app/src/command.rs` : un verbe
  puis le nom d'une app installée, et rien d'autre dans la dictée ; sinon c'est du
  texte. Aucun modèle n'interprète l'ordre, il part dès la pause, sans attendre le
  raccourci. Réglage « Ouvrir tes apps à la voix », activé par défaut.
- **L'apparence se choisit** (2026-12-26). Le cahier ne plaira pas à tout le
  monde : la première question de l'introduction est « quelle apparence ? ». La
  structure des pages est la même partout, professionnelle ; une apparence ne
  change que les écritures, les couleurs, les surfaces et le dessin de la voix. `theme::Style` : Cahier (par défaut,
  en premier), Net, Contraste.
- **Pas de gros boutons** (2026-12-26). Le bouton principal fait 32 points de
  haut, comme les autres commandes : c'est sa couleur qui le distingue.
- **Net ressemble à Hex** (2026-12-26, github.com/anomalyco/hex) : fond profond,
  page en panneau posé dessus, cartes grises, titres de partie effacés, bouton
  principal noir ou blanc, la couleur pour les petits signaux seulement. La bande
  y est toujours sombre et la voix y est un champ de points. En bas de la
  navigation, sa signature : filet, version, « Quitter », « Fait avec Rune ».
- **L'introduction avance par des actes** (2026-12-26) : apparence, modèle, micro,
  raccourci, autorisation, première phrase, premier ordre, démarrage. Une étape finit quand
  la chose est vraiment faite, pas quand on clique « suivant ». Réglages > Aide et
  données permet de la revoir.
- **La fin de l'introduction ne bouge pas** (2026-12-26). À partir de la première
  phrase, une page neuve : la phrase et les boutons gardent leur place, une étape
  remplace l'autre sans fondu. Pendant un essai, le micro s'arrête quand la
  personne se tait (20 s au plus) et quand elle quitte l'étape ; la bande
  flottante reste cachée.
- **La version est 0.3.1** (2026-12-26), dans l'app comme sur le site. Elle
  remplace 4.0.0 ; l'ancienne app Tauri portait 3.1.0.
- **Sur Mac, jamais Ctrl + Espace** (2026-12-26) : inutilisable là-bas. Le
  raccourci livré y est Maj + Cmd + Espace, et Ctrl + Maj + S pour les sessions.
  Windows garde Ctrl + Espace.
- **Le raccourci n'est jamais muet** (2026-12-26). L'introduction ne le retient que
  si on la regarde ; fermée ou derrière une autre app, il dicte pour de vrai. S'il
  ne peut pas encore servir, la bande dit pourquoi.
- **L'accord Accessibilité se donne en glissant l'app** (2026-12-26), comme dans
  Hex. « Autoriser » ouvre la liste du Mac ; une bande avec Flash STT à glisser
  suit la fenêtre Réglages Système et part quand elle se ferme ou que l'accord
  est donné (`app/src/ui/guide.rs`). Dès macOS 27.3, la liste refuse ce geste :
  l'app fait alors la demande habituelle.
- **Le démarrage avec la machine se demande** (2026-12-26), à la fin de
  l'introduction, il ne s'impose pas. Lancée par le système, l'app attend dans la
  barre des menus sans fenêtre ; ouverte à la main, elle montre sa fenêtre.
- **Rien ne part sur internet sans qu'on le demande** : la page Modèles
  n'interroge Hugging Face qu'au clic sur « Chercher ».
- **Les données de la v3 sont reprises** : même dossier, mêmes formats.
- **Sessions sur Mac** : micro seulement, le son de l'ordinateur n'est pas capté.

## Vérifier

`cargo test --lib` rend chaque scène en trois apparences, trois tailles et deux thèmes. Après une
retouche visuelle, regarde vraiment l'écran (`--snap`, voir le README) en clair,
en sombre et en 680 x 520.

`website/src/site.ts` porte la version et la taille du fichier réellement servi :
à changer au moment où l'installeur change, pas avant. Les captures du site sont
des `--snap` de l'app, les icônes se refont avec `node icons.mjs`.
