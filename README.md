# Flash STT 0.4.4

Pilote ton ordinateur à la voix : tu dis ce que tu veux, Flash STT ouvre l'app,
clique et écrit à ta place. Il attend ton accord avant d'envoyer, payer ou
supprimer. Gratuit et open source. Le pilotage marche sur Mac (puce Apple,
macOS 15 ou plus) ; sous Windows, l'app dicte.

Site : https://flashstt.zecreator.com

L'app Mac est écrite en [Blood](https://blood-lang.org), dans `blood/` : interface
native (ni navigateur embarqué, ni JavaScript), moteur transcribe.cpp (ggml, Metal).
L'app Windows en ligne est encore l'ancienne ; `app/` garde la version Rust qui la suit.

## Fonctionnalités

- **Demander quelque chose** (`Maj+Cmd+Espace`, Mac) : « Réponds à Paul que
  j'arrive », « Fais 200 plus 100 sur la calculatrice ». Le micro reste ouvert et
  l'app enchaîne. Elle lit le nom des boutons et des champs à l'écran, sans image,
  et avance geste par geste. « C'est d'accord » accepte, « stop » arrête.
- **Un clic installe tout** : « Commencer » télécharge ce qu'il faut (3,3 Go), pendant
  que l'introduction règle le micro, le raccourci et l'autorisation.
- **Choisir qui réfléchit** : un modèle sur ton Mac (Qwen 3.5 4B, son moteur est livré
  dans l'app), Claude Code, Codex ou OpenCode.
- **Ordres courts** : « Clique sur Nouveau message », « Ferme l'onglet »,
  « Baisse le son ». Aucun modèle ne les interprète.
- **Dicter un texte** dans l'app ouverte, transcrit sur ton ordinateur :
  `Ctrl+Maj+A` sur Mac, `Ctrl+Espace` sous Windows (configurable), modes manuel
  (défaut : second appui pour arrêter), VAD (arrêt auto après 1,5 s de silence) ou
  push-to-talk. `Échap` annule l'enregistrement. `Ctrl+Shift+P` met en pause :
  modèle déchargé, hotkey désactivée.
- **Ouvrir une app à la voix** : dis seulement « Ouvre Spotify », l'app s'ouvre
  dès que tu te tais et rien n'est écrit. Désactivable dans Réglages > Texte.
- **3 modes d'insertion** : collage via presse-papier (défaut ; le texte reste
  dans le presse-papier, restauration de l'ancien contenu en option), frappe
  directe (SendInput Unicode, accents et emoji inclus, presse-papier jamais
  touché), ou presse-papier seul.
- **Modèles** : aucun n'est livré avec l'app, tu choisis le tien au premier
  lancement. Catalogue recommandé + recherche live sur Hugging Face,
  téléchargement avec pause/reprise. Détection du cache HF partagé (modèles
  déjà téléchargés par d'autres apps).
  - Whisper `.bin` (Large v3 Turbo Q5_0 recommandé, Small, Large v3, Medium…)
  - GGUF transcribe.cpp, dont **Nemotron 3.5 Streaming** (aperçu en direct
    natif) et Parakeet.
- **GPU NVIDIA (CUDA)** avec repli CPU automatique sur un PC sans NVIDIA.
  Chargement du modèle au lancement, déchargement auto après N min
  d'inactivité.
- **Transcription de fichiers audio** (glisser-déposer sur l'accueil).
- **Historique** des transcriptions (SQLite), overlay d'enregistrement
  non-focusable, sons, trois apparences au choix (Cahier, Net, Contraste), thème clair/sombre/système, icône dans la zone de
  notification.

## Compiler

Le site est dans `website/`.

**Mac** (Apple silicon) : il faut [Blood](https://blood-lang.org) 0.0.24, Xcode et CMake.

```bash
cd blood
blood test view   # ou core, mac, speech, engine, pilot, app
./bundle.sh       # build/Flash-STT-<version>-Mac.dmg
```

Pour écrire dans les autres apps, macOS demande d'autoriser Flash STT dans
Réglages Système > Confidentialité et sécurité > Accessibilité. « Autoriser »
ouvre cette liste et montre Flash STT juste en dessous : il suffit de l'y glisser.

**Windows** (version Rust, toolchain MSVC) :

- **CUDA Toolkit 12.x** dans `C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\`
- **LLVM** dans `C:\Program Files\LLVM` (libclang pour bindgen)
- **Ninja** dans le PATH : les fichiers CUDA se compilent en parallèle

```powershell
cd app
cargo run --config windows.toml
```

Pour distribuer, les options CMake (pas de `-march=native`, plusieurs
générations de cartes) ne sont passées qu'au build release :

```bash
TRANSCRIBE_CMAKE_ARGS="-DGGML_NATIVE=OFF -DCMAKE_CUDA_ARCHITECTURES=75-real;86-real;89-real;120-real;75-virtual" \
  cargo build --release --config windows.toml
```

`cublas64_12.dll` et `cublasLt64_12.dll` (environ 770 Mo) se livrent à côté de
l'exe. `app/build.rs` les copie depuis `CUDA\<version>\bin` vers `app/dlls/`,
elles ne sont pas versionnées. Les modèles, eux, ne sont jamais dans le paquet.

## Données

`%APPDATA%\com.flashstt.app\` sous Windows, `~/Library/Application
Support/Flash STT/` sur Mac : `models`, réglages, historique, logs. Le
format n'a pas changé depuis la v3 : les réglages et l'historique sont repris.

## Tests de la version Rust

```bash
cd app
cargo test --lib
```

- Sous Windows : `FLASHSTT_TEST_BUILD=1` (manifeste Common-Controls v6) et
  `--config windows.toml -- --test-threads=1` (mémoire de la carte graphique).
- Tests sur vrais modèles, sautés si absents :
  `FLASHSTT_TEST_MODEL=<chemin .bin/.gguf>`, `FLASHSTT_TEST_NEMOTRON=<dossier>`.
- Voir un écran sans lancer l'app :
  `cargo run -- --snap ecran.png --scene preview --size 1040x720`. Les scènes
  sont dans `app/src/ui/samples.rs`.

## Licence

[MIT](LICENSE)
