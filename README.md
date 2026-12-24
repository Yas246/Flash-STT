# Flash STT v3

Transcription vocale **100 % locale** pour Windows : tu appuies une hotkey
n'importe où, tu parles, et ton texte est écrit directement dans l'application
au focus.

Rust + Tauri v2 (WebView2) · moteur transcribe.cpp (ggml, CUDA) · UI Svelte 5.

## Fonctionnalités

- **Hotkey globale** `Ctrl+Espace` (configurable) — modes manuel (défaut :
  second appui pour arrêter), VAD (arrêt auto après 1,5 s de silence) ou
  push-to-talk. `Échap` annule
  l'enregistrement. `Ctrl+Shift+P` met en pause : modèle déchargé, hotkey
  désactivée.
- **3 modes d'insertion** : collage via presse-papier (défaut ; le texte reste
  dans le presse-papier, restauration de l'ancien contenu en option), frappe
  directe (SendInput Unicode, accents et emoji inclus, presse-papier jamais
  touché), ou presse-papier seul.
- **Modèles** : catalogue recommandé + recherche live sur Hugging Face,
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
  non-focusable, sons, thème clair/sombre/système, icône dans la zone de
  notification.

## Prérequis de build

- Node.js + Rust (toolchain MSVC)
- **CUDA Toolkit 12.x** dans `C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\`
  (le build prend automatiquement la version la plus récente installée)
- **LLVM** dans `C:\Program Files\LLVM` (libclang pour bindgen — voir
  `src-tauri/.cargo/config.toml`)

### DLL CUDA

`cublas64_12.dll` et `cublasLt64_12.dll` (~770 Mo) doivent être livrées à côté
de l'exe. Elles **ne sont pas versionnées** : `src-tauri/build.rs` les copie
depuis `CUDA\<version>\bin` vers `src-tauri/dlls/` à chaque build, puis Tauri
les embarque comme ressources. Sans CUDA Toolkit, le bundle échoue (ressources
manquantes).

## Dev

```bash
npm install
npm run tauri dev
```

## Build de distribution

Les args CMake de distribution (pas de `-march=native`, CUDA multi-architecture)
ne sont passés qu'au build release :

```bash
TRANSCRIBE_CMAKE_ARGS="-DGGML_NATIVE=OFF -DCMAKE_CUDA_ARCHITECTURES=75-real;86-real;89-real;120-real;75-virtual" \
  npm run tauri build
```

Le release utilise `lto = "thin"` : le LTO complet sature la RAM sur une
machine à 16 Go.

Le build CMake de ggml passe par **Ninja** (`src-tauri/.cargo/config.toml`) :
les fichiers CUDA sont compilés en parallèle (6 à la fois, plafond RAM) au
lieu d'un par un avec le générateur Visual Studio. Ninja doit être dans le
PATH. Après un changement de générateur :
`cargo clean -p transcribe-cpp-sys` (et `--release`).

## Données

Tout est dans `%APPDATA%\com.flashstt.app\` : `models\`, réglages, historique,
logs. Les modèles se téléchargent depuis la page **Modèles** de l'app.

## Tests

```bash
cd src-tauri
FLASHSTT_TEST_BUILD=1 cargo test --lib -- --test-threads=1
```

- `FLASHSTT_TEST_BUILD=1` embarque le manifest Common-Controls v6 dans le
  binaire de test (sinon `STATUS_ENTRYPOINT_NOT_FOUND` au chargement).
- `--test-threads=1` : les tests GPU échouent en parallèle (contention VRAM).
- Tests sur vrais modèles (sautés si absents) :
  `FLASHSTT_TEST_MODEL=<chemin .bin/.gguf>`, `FLASHSTT_TEST_NEMOTRON=<dossier>`.
- Diagnostic : `FLASHSTT_DUMP_FALLBACK=1` écrit l'audio en WAV quand le
  streaming natif renvoie un texte vide.

## Licence

[MIT](LICENSE)
