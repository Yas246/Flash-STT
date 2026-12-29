# Flash STT 0.3.2

Dictée vocale **100 % locale** pour Windows et macOS : tu appuies sur un
raccourci n'importe où, tu parles, et ton texte est écrit directement dans
l'application au focus.

Tout est en Rust : interface native avec [Rune](https://github.com/anomalyco/rune)
(ni navigateur embarqué, ni JavaScript), moteur transcribe.cpp (ggml, CUDA sous
Windows, Metal sur Mac).

## Aperçu

![La page Dictée, apparence Cahier, thème sombre](website/public/captures/dictee-nuit.webp)

| | |
|---|---|
| ![Historique, thème clair](website/public/captures/historique-jour-petit.webp) | ![Trois apparences](website/public/captures/apparence-nuit-petit.webp) |
| **Historique** : tout se recherche, avec ou sans accents. | **Trois apparences** : Cahier, Net, Contraste. |

## Fonctionnalités

- **Hotkey globale** `Ctrl+Espace` sous Windows, `Maj+Cmd+Espace` sur Mac (configurable), modes manuel (défaut :
  second appui pour arrêter), VAD (arrêt auto après 1,5 s de silence) ou
  push-to-talk. `Échap` annule
  l'enregistrement. `Ctrl+Shift+P` met en pause : modèle déchargé, hotkey
  désactivée.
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

### Lequel choisir ?

Pourcentages d'erreur en français (WER, jeu FLEURS), mesurés par le
benchmark de Telegram TinyASR, une même méthode pour tous :

| Modèle | Taille | Erreur en français | Écrit pendant que tu parles | Pour qui |
|---|---|---|---|---|
| **Whisper Turbo allégé** (recommandé) | 574 Mo | 5,5 % | aperçu | La meilleure qualité |
| **Nemotron 3.5** | 717 Mo | non comparé ici | oui, natif | La vitesse, les réunions en direct |
| **Whisper Small** | 466 Mo | 14,4 % | non | Les PC sans carte graphique |
| **Whisper Tiny** | 78 Mo | 45,5 % | non | Juste pour essayer |
| TinyASR (Telegram) | 38 Mo | 8,8 % | oui | Bientôt : l'essai en une minute (dès que le moteur le lit) |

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
