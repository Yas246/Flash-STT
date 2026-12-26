# Flash STT 0.3.1

Pilote ton ordinateur à la voix : tu dis ce que tu veux, Flash STT ouvre l'app,
clique et écrit à ta place. Il attend ton accord avant d'envoyer, payer ou
supprimer. Gratuit et open source. Le pilotage marche sur Mac (puce Apple) ;
sous Windows, l'app dicte et ouvre des apps.

Site : https://flashstt.zecreator.com

Tout est en Rust : interface native avec [Rune](https://github.com/anomalyco/rune)
(ni navigateur embarqué, ni JavaScript), moteur transcribe.cpp (ggml, CUDA sous
Windows, Metal sur Mac).

## Fonctionnalités

- **Demander quelque chose** (`Ctrl+Maj+A`, Mac) : « Réponds à Paul que
  j'arrive ». L'app lit le nom des boutons et des champs à l'écran, sans image,
  et avance geste par geste. Le même raccourci accepte ou arrête.
- **Choisir qui réfléchit** : un modèle sur ton Mac (Qwen 3.5 4B, avec
  `brew install llama.cpp`), Claude Code, Codex ou OpenCode.
- **Ordres courts** : « Clique sur Nouveau message », « Ferme l'onglet »,
  « Baisse le son ». Aucun modèle ne les interprète.
- **Dicter un texte** dans l'app ouverte, transcrit sur ton ordinateur.
- **Hotkey globale** `Ctrl+Espace` sous Windows, `Maj+Cmd+Espace` sur Mac (configurable), modes manuel (défaut :
  second appui pour arrêter), VAD (arrêt auto après 1,5 s de silence) ou
  push-to-talk. `Échap` annule
  l'enregistrement. `Ctrl+Shift+P` met en pause : modèle déchargé, hotkey
  désactivée.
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

L'app est dans `app/`, le site dans `website/`. Il faut Rust et CMake.

**Mac** (Apple silicon) :

```bash
cd app
cargo run --release
```

Pour écrire dans les autres apps, macOS demande d'autoriser Flash STT dans
Réglages Système > Confidentialité et sécurité > Accessibilité. « Autoriser »
ouvre cette liste et montre Flash STT juste en dessous : il suffit de l'y glisser.

**Windows** (toolchain MSVC) :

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
Support/com.flashstt.app/` sur Mac : `models`, réglages, historique, logs. Le
format n'a pas changé depuis la v3 : les réglages et l'historique sont repris.

## Tests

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
