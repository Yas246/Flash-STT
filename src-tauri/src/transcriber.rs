//! Transcription whisper.cpp derrière le trait `Transcriber`.
//!
//! Note : le modèle est chargé à chaque dictée en Phase 1 (load + transcribe +
//! drop) — un cache de modèle chargé en continu arrivera en Phase 2/3.

use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranscribeError {
    #[error("model load failed: {0}")]
    Load(String),
    #[error("inference failed: {0}")]
    Infer(String),
    #[error("empty audio")]
    Empty,
}

/// Un segment de transcription horodaté (ms, relatif à l'audio transcrit).
#[derive(Debug, Clone, PartialEq)]
pub struct TimedText {
    pub t0_ms: i64,
    pub t1_ms: i64,
    pub text: String,
}

/// Un seul segment couvrant tout l'audio (modèle sans horodatage).
pub fn whole(text: String, n_samples: usize) -> Vec<TimedText> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    vec![TimedText { t0_ms: 0, t1_ms: (n_samples as i64) * 1000 / 16_000, text }]
}

pub trait Transcriber: Send {
    fn transcribe(&mut self, samples: &[f32]) -> Result<String, TranscribeError>;

    /// Transcription en segments horodatés (diarisation des sessions).
    /// Par défaut : un seul segment couvrant tout l'audio.
    fn transcribe_timed(&mut self, samples: &[f32]) -> Result<Vec<TimedText>, TranscribeError> {
        let text = self.transcribe(samples)?;
        Ok(whole(text, samples.len()))
    }

    /// Modèle streaming : transcribe() retourne un delta, flush() le texte complet.
    fn is_streaming(&self) -> bool {
        false
    }

    fn flush(&mut self) -> Option<String> {
        None
    }

    /// Jeton d'annulation de l'inférence en cours (None = non annulable).
    /// L'engine le déclenche au timeout : sans lui, l'inférence continuerait
    /// en arrière-plan en gardant le modèle verrouillé.
    fn cancel_token(&self) -> Option<transcribe_cpp::CancelToken> {
        None
    }

    /// Streaming natif cache-aware (Nemotron GGUF) : le modèle consomme
    /// l'audio par chunks et maintient son contexte — texte incrémental propre
    /// sans re-transcription (impossible avec un modèle batch comme Whisper).
    fn supports_native_streaming(&self) -> bool {
        false
    }

    /// Exécute tout le cycle stream sur ce transcriber : le Stream emprunte la
    /// session pour toute sa durée, donc cette fonction le possède entièrement.
    /// - `audio_rx` : chunks 16 kHz mono poussés par le callback de capture ;
    /// - `stop` : mis à true par l'engine à la fin de l'enregistrement ;
    /// - `on_preview` : instantané du texte courant (committed + tentative),
    ///   à afficher EN REMPLACEMENT du précédent — pas un delta.
    fn run_native_stream(
        &mut self,
        _audio_rx: std::sync::mpsc::Receiver<Vec<f32>>,
        _stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _on_preview: Box<dyn FnMut(String) + Send>,
    ) -> NativeStreamOutcome {
        NativeStreamOutcome::default()
    }
}

/// Résultat d'un stream natif (voir [`Transcriber::run_native_stream`]).
#[derive(Debug, Default)]
pub struct NativeStreamOutcome {
    /// Texte final du stream (None si le stream a échoué).
    pub text: Option<String>,
    /// Échantillons réellement consommés par le modèle : à comparer au total
    /// capturé pour savoir si le stream a traité toute la dictée.
    pub fed_samples: usize,
}

/// Environnement ONNX Runtime : UN SEUL par process (les recréer échoue avec
/// "only one environment is allowed per process"). Initialisé paresseusement
/// puis cloné pour chaque chargement de modèle.
fn ort_config() -> parakeet_rs::ExecutionConfig {
    static ORT_ENV: std::sync::OnceLock<parakeet_rs::ExecutionConfig> = std::sync::OnceLock::new();
    ORT_ENV
        .get_or_init(|| {
            let env = parakeet_rs::ort::init()
                .build()
                .expect("ONNX Runtime init failed");
            parakeet_rs::ExecutionConfig::new().with_environment(env)
        })
        .clone()
}

/// Type de moteur détecté depuis le chemin du modèle :
/// dossier avec `encoder.onnx` → Nemotron streaming (parakeet-rs) ;
/// fichier `.bin` → whisper.cpp.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EngineKind {
    Whisper,
    Nemotron,
    Gguf,
}

pub fn detect_kind(path: &Path) -> EngineKind {
    if path.is_dir() && path.join("encoder.onnx").exists() {
        EngineKind::Nemotron
    } else if path.extension().map(|e| e == "gguf").unwrap_or(false) {
        EngineKind::Gguf
    } else {
        EngineKind::Whisper
    }
}

/// Modèle streaming Nemotron : garde l'état cache-aware entre les feeds.
/// `transcribe` retourne le delta de texte (partiels) ; `flush` retourne
/// tout le texte accumulé et réinitialise la session.
pub struct NemotronTranscriber {
    inner: parakeet_rs::Nemotron,
    accumulated: String,
}

impl NemotronTranscriber {
    pub fn new(model_dir: &Path) -> Result<Self, TranscribeError> {
        let inner =
            parakeet_rs::Nemotron::from_pretrained(model_dir, Some(ort_config()))
                .map_err(|e| TranscribeError::Load(format!("{e}")))?;
        Ok(Self { inner, accumulated: String::new() })
    }
}

impl Transcriber for NemotronTranscriber {
    fn transcribe(&mut self, samples: &[f32]) -> Result<String, TranscribeError> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        // Le modèle bufferise en interne : on peut n'envoyer que le delta.
        let delta_text = self
            .inner
            .transcribe_chunk(samples)
            .map_err(|e| TranscribeError::Infer(format!("{e}")))?;
        let delta = delta_text.trim().to_string();
        if !delta.is_empty() {
            if !self.accumulated.is_empty() {
                self.accumulated.push(' ');
            }
            self.accumulated.push_str(&delta);
            return Ok(delta);
        }
        Ok(String::new())
    }

    /// Fin d'enregistrement : le texte complet accumulé, session réinitialisée.
    fn flush(&mut self) -> Option<String> {
        if self.accumulated.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut self.accumulated))
    }

    fn is_streaming(&self) -> bool {
        true
    }
}

/// Modèle GGUF (transcribe.cpp) : Parakeet, Nemotron streaming, Whisper GGUF…
/// 60+ variantes handy-computer. Streaming natif quand le modèle le déclare
/// (`supports_native_streaming`), batch sinon.
pub struct GgufTranscriber {
    model: transcribe_cpp::Model,
    session: transcribe_cpp::Session,
    language: Option<String>,
    cancel: transcribe_cpp::CancelToken,
}

impl GgufTranscriber {
    pub fn new_bin(
        model_file: &Path,
        force_cpu: bool,
        force_cuda: bool,
        language: Option<String>,
    ) -> Result<Self, TranscribeError> {
        Self::new(model_file, force_cpu, force_cuda, language)
    }

    pub fn new(
        model_file: &Path,
        force_cpu: bool,
        force_cuda: bool,
        language: Option<String>,
    ) -> Result<Self, TranscribeError> {
        use transcribe_cpp::Backend;
        let options = transcribe_cpp::ModelOptions {
            backend: if force_cpu {
                Backend::Cpu
            } else if force_cuda {
                Backend::Cuda
            } else {
                Backend::Auto
            },
            ..Default::default()
        };
        let model = transcribe_cpp::Model::load_with(model_file, &options)
            .map_err(|e| TranscribeError::Load(format!("{e}")))?;
        let mut session = model
            .session()
            .map_err(|e| TranscribeError::Load(format!("{e}")))?;
        let cancel = transcribe_cpp::CancelToken::new();
        session.set_cancel_token(&cancel);
        Ok(Self { model, session, language, cancel })
    }

    /// Une passe batch : langue choisie, autodétection si le modèle la refuse.
    fn run_batch(&mut self, samples: &[f32]) -> Result<transcribe_cpp::Transcript, TranscribeError> {
        let opts = transcribe_cpp::RunOptions {
            language: self.language.clone(),
            ..Default::default()
        };
        // Pas de buffer interne : chaque appel transcrit exactement les
        // échantillons reçus (le buffer d'origine s'accumulait entre dictées
        // et partiels — résultat vide/n'importe quoi dès la 2e dictée).
        let result = match self.session.run(samples, &opts) {
            Ok(r) => r,
            // Certains modèles (ex. GGUF Nemotron, biaisé EN) rejettent la
            // langue choisie : on retombe sur l'autodétection du modèle.
            Err(e) if e.to_string().contains("unsupported language") => {
                log::warn!(
                    "Langue {:?} non supportée par ce modèle — bascule en autodétection",
                    self.language
                );
                self.session
                    .run(samples, &transcribe_cpp::RunOptions { language: None, ..Default::default() })
                    .map_err(|e| TranscribeError::Infer(format!("{e}")))?
            }
            Err(e) => return Err(TranscribeError::Infer(format!("{e}"))),
        };
        if self.session.was_aborted() {
            return Err(TranscribeError::Infer("inférence annulée".into()));
        }
        Ok(result)
    }
}


impl Transcriber for GgufTranscriber {
    fn transcribe(&mut self, samples: &[f32]) -> Result<String, TranscribeError> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        let result = self.run_batch(samples)?;
        Ok(crate::postprocess::clean(result.text.trim()))
    }

    fn transcribe_timed(&mut self, samples: &[f32]) -> Result<Vec<TimedText>, TranscribeError> {
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let result = self.run_batch(samples)?;
        // Segments horodatés (Whisper) ; au moindre segment sans temps, on
        // garde le texte complet en un bloc plutôt que d'en perdre une partie.
        let all_timed = !result.segments.is_empty() && result.segments.iter().all(|s| s.t1_ms > s.t0_ms);
        if !all_timed {
            return Ok(whole(crate::postprocess::clean(result.text.trim()), samples.len()));
        }
        Ok(result
            .segments
            .iter()
            .map(|s| TimedText {
                t0_ms: s.t0_ms,
                t1_ms: s.t1_ms,
                text: crate::postprocess::clean(s.text.trim()),
            })
            .filter(|s| !s.text.is_empty())
            .collect())
    }


    fn cancel_token(&self) -> Option<transcribe_cpp::CancelToken> {
        Some(self.cancel.clone())
    }

    fn supports_native_streaming(&self) -> bool {
        // Capacité déclarée par le modèle lui-même (Nemotron streaming,
        // Parakeet Unified, Moonshine streaming…) plutôt que déduite de son
        // nom de fichier.
        self.model
            .capabilities()
            .map(|c| c.supports_streaming)
            .unwrap_or(false)
    }

    fn run_native_stream(
        &mut self,
        audio_rx: std::sync::mpsc::Receiver<Vec<f32>>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        mut on_preview: Box<dyn FnMut(String) + Send>,
    ) -> NativeStreamOutcome {
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        // Nemotron 3.5 = multilingue à autodétection native : language=None est
        // le bon réglage (forcer une langue peut donner "unsupported language").
        let run_opts = transcribe_cpp::RunOptions {
            language: None,
            ..Default::default()
        };
        // Le Stream emprunte self.session pour TOUTE sa durée : c'est le motif
        // Handy (le worker thread possède le transcriber pendant le stream).
        let mut stream = match self.session.stream(&run_opts, &transcribe_cpp::StreamOptions::default()) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("stream begin failed: {e}");
                return NativeStreamOutcome::default();
            }
        };
        let mut fed = 0usize;
        let mut rejected = 0u32;
        let mut last_emit = std::time::Instant::now();
        // Point unique pour nourrir le modèle. Retourne false si le stream est
        // en échec (il ne se rétablit pas : l'engine replie sur le batch).
        let mut feed = |stream: &mut transcribe_cpp::Stream,
                        chunk: &[f32],
                        on_preview: &mut dyn FnMut(String)|
         -> bool {
            match stream.feed(chunk) {
                Ok(update) => {
                    fed += chunk.len();
                    // Le texte bouge à chaque chunk : l'UI n'a pas besoin de
                    // 100 mises à jour par seconde, sauf pour du texte validé.
                    if update.result_changed {
                        let text = stream.text().display();
                        let due = update.committed_changed || last_emit.elapsed().as_millis() >= 120;
                        if due && !text.trim().is_empty() {
                            last_emit = std::time::Instant::now();
                            on_preview(text);
                        }
                    }
                    true
                }
                Err(e) => {
                    rejected += 1;
                    let failed = stream.last_status().is_some();
                    if rejected <= 3 {
                        log::warn!("stream feed rejeté ({e}) : {}", if failed { "stream en échec" } else { "chunk ignoré" });
                    }
                    !failed
                }
            }
        };
        loop {
            if stop.load(Ordering::Relaxed) {
                // Écoule l'audio capturé mais pas encore consommé, borné dans
                // le temps : un stream à la traîne finit par le repli batch.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
                let mut healthy = true;
                while healthy {
                    match audio_rx.try_recv() {
                        Ok(chunk) => {
                            healthy = feed(&mut stream, &chunk, on_preview.as_mut());
                            if std::time::Instant::now() > deadline {
                                break;
                            }
                        }
                        Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
                    }
                }
                break;
            }
            match audio_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(chunk) => {
                    if !feed(&mut stream, &chunk, on_preview.as_mut()) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                // Plus personne ne parle au stream (session fermée) : fin.
                Err(RecvTimeoutError::Disconnected) => stop.store(true, Ordering::Relaxed),
            }
        }
        drop(feed);
        let text = match stream.finalize() {
            Ok(_) => {
                let t = stream.text();
                let text = crate::postprocess::clean(t.display().trim());
                log::info!(
                    "stream finalize: {} caractères pour {} échantillons consommés",
                    text.chars().count(),
                    fed
                );
                Some(text)
            }
            Err(e) => {
                log::warn!("stream finalize failed: {e}");
                None
            }
        };
        NativeStreamOutcome { text, fed_samples: fed }
    }

    fn flush(&mut self) -> Option<String> {
        // Batch : le texte complet a déjà été produit par transcribe().
        None
    }
}

#[cfg(test)]
mod engine_tests {
    use super::*;
    use std::path::PathBuf;

    use super::test_support::{expect_recognized, load_wav_16k, nemotron_gguf};

    /// Nemotron streaming ONNX (dossier complet dans appdata).
    #[test]
    fn nemotron_onnx_transcribes_known_speech() {
        let mut dir = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("com.flashstt.app")
            .join("models")
            .join("nemotron-3.5-asr-streaming-0.6b-onnx");
        if !dir.join("encoder.onnx").exists() {
            dir = std::env::var("FLASHSTT_TEST_NEMOTRON")
                .map(PathBuf::from)
                .unwrap_or_default();
            if dir.as_os_str().is_empty() {
                eprintln!("modèle Nemotron absent — skippé");
                return;
            }
        }
        let mut t = NemotronTranscriber::new(&dir).unwrap();
        let samples = load_wav_16k();
        // Streaming : on nourrit par chunks de 560 ms comme en dictée réelle.
        let chunk = 8960;
        let mut full = String::new();
        for piece in samples.chunks(chunk) {
            if let Ok(delta) = t.transcribe(piece) {
                full.push_str(&delta);
                full.push(' ');
            }
        }
        if let Some(final_text) = t.flush() {
            full.push_str(&final_text);
        }
        eprintln!("NEMOTRON ONNX: {full:?}");
        assert!(expect_recognized(&full), "transcription Nemotron inattendue: {full:?}");
    }

    /// Nemotron GGUF (transcribe.cpp) — détecte le cache HF partagé.
    #[test]
    fn gguf_nemotron_transcribes_known_speech() {
        let cache = std::env::var("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".cache")
            .join("huggingface")
            .join("hub")
            .join("models--handy-computer--nemotron-3.5-asr-streaming-0.6b-gguf");
        let mut gguf: Option<PathBuf> = None;
        if let Ok(snap) = std::fs::read_dir(cache.join("snapshots")) {
            for d in snap.flatten() {
                if let Ok(files) = std::fs::read_dir(d.path()) {
                    for f in files.flatten() {
                        let name = f.file_name().to_string_lossy().to_string();
                        if name.ends_with(".gguf") {
                            gguf = Some(f.path());
                        }
                    }
                }
            }
        }
        let Some(path) = gguf else {
            eprintln!("GGUF Nemotron absent du cache — skippé");
            return;
        };
        eprintln!("GGUF utilisé: {}", path.display());
        let samples = load_wav_16k();
        // Compare Auto (GPU si dispo) vs CPU forcé — un modèle streaming peut
        // échouer silencieusement sur GPU (GTX 1650 sans tensor cores).
        let mut auto = GgufTranscriber::new(&path, false, false, None).unwrap();
        let out_auto = auto.transcribe(&samples).unwrap_or_default();
        eprintln!("NEMOTRON GGUF (auto): {out_auto:?}");
        let mut cpu = GgufTranscriber::new(&path, true, false, None).unwrap();
        let out_cpu = cpu.transcribe(&samples).unwrap_or_default();
        eprintln!("NEMOTRON GGUF (cpu):  {out_cpu:?}");
        let best = if expect_recognized(&out_auto) { &out_auto } else { &out_cpu };
        assert!(expect_recognized(best), "aucune transcription valide (auto ni cpu)");

        // Langue forcée non supportée par ce modèle -> fallback autodétection
        // (régression verrouillée : "unsupported language" tuait la dictée).
        let mut fr = GgufTranscriber::new(&path, false, false, Some("fr".into())).unwrap();
        let out_fr = fr.transcribe(&samples).unwrap_or_default();
        eprintln!("NEMOTRON GGUF (fr->fallback): {out_fr:?}");
        assert!(expect_recognized(&out_fr), "fallback langue fr: {out_fr:?}");
    }

    /// .bin (whisper.cpp) via transcribe.cpp — un seul ggml dans l'exe, CUDA natif.
    /// Backend Auto = GPU si présent. Affiche le backend réellement utilisé.
    #[test]
    fn bin_backend_and_transcription() {
        // Capture les logs ggml (l'erreur/le backend CUDA sont sinon invisibles).
        let log_path = std::env::temp_dir().join("flashstt3_cuda_test.log");
        let _ = std::fs::remove_file(&log_path);
        crate::logging::init(&log_path, log::LevelFilter::Info);
        let path = std::env::var("FLASHSTT_TEST_MODEL").unwrap_or_default();
        if path.is_empty() {
            eprintln!("FLASHSTT_TEST_MODEL non défini — skippé");
            return;
        }
        let mut t = GgufTranscriber::new_bin(Path::new(&path), false, false, Some("fr".into()))
            .unwrap();
        assert!(!t.supports_native_streaming(), "un Whisper .bin est un modèle batch");
        let samples = load_wav_16k();
        let out = t.transcribe(&samples).unwrap();
        eprintln!("BIN (transcribe.cpp, backend auto): {out:?}");
        let logged = std::fs::read_to_string(&log_path).unwrap_or_default();
        eprintln!("--- LOG ggml ---
{logged}");
        assert!(expect_recognized(&out), "transcription .bin inattendue: {out:?}");
    }

    /// Pattern réel de l'app : le transcriber reste en CACHE entre les dictées
    /// et reçoit des partiels (fenêtres) intercalés. Régression verrouillée :
    /// l'ancien buffer interne ne se vidait jamais -> vide/charabia dès la 2e
    /// dictée (le test unitaire simple passait, l'app échouait).
    #[test]
    fn cached_transcriber_survives_partials_and_repeat() {
        let path = std::env::var("FLASHSTT_TEST_MODEL").unwrap_or_default();
        if path.is_empty() {
            eprintln!("FLASHSTT_TEST_MODEL non défini — skippé");
            return;
        }
        let samples = load_wav_16k();
        let mut t = GgufTranscriber::new_bin(Path::new(&path), false, false, None).unwrap();
        // dictée 1
        let out1 = t.transcribe(&samples).unwrap();
        assert!(expect_recognized(&out1), "dictée 1: {out1:?}");
        // deux « partiels » comme l'app (fenêtres glissantes)
        let _ = t.transcribe(&samples[samples.len() / 2..]).unwrap();
        let _ = t.transcribe(&samples[..160_000.min(samples.len())]).unwrap();
        // dictée 2 sur le même transcriber caché
        let out2 = t.transcribe(&samples).unwrap();
        assert!(
            expect_recognized(&out2),
            "dictée 2 polluée par le buffer interne: {out2:?}"
        );
    }
    /// Streaming natif (Nemotron GGUF "streaming") : chunks de 10 ms comme le
    /// callback du micro, prévisualisations émises, tout l'audio consommé à
    /// l'arrêt même envoyé d'un bloc, texte final reconnu.
    #[test]
    fn native_stream_transcribes_known_speech() {
        let Some(path) = nemotron_gguf() else { return };
        let mut t = GgufTranscriber::new(&path, false, false, None).unwrap();
        assert!(t.supports_native_streaming(), "ce modèle doit déclarer le streaming natif");
        let samples = load_wav_16k();
        let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
        let previews: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        // Tout l'audio part d'un bloc : le worker doit écouler la file avant
        // de conclure (c'était le talon de la dictée qui était perdu).
        for piece in samples.chunks(160) {
            tx.send(piece.to_vec()).unwrap();
        }
        drop(tx);
        let previews2 = std::sync::Arc::clone(&previews);
        let out = t.run_native_stream(
            rx,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            Box::new(move |p| previews2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(p)),
        );
        let text = out.text.expect("finalize doit produire un texte");
        eprintln!(
            "STREAM: {text:?} | {} prévisualisations | {}/{} échantillons consommés",
            previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len(),
            out.fed_samples,
            samples.len()
        );
        assert!(expect_recognized(&text), "texte final streaming inattendu: {text:?}");
        assert_eq!(out.fed_samples, samples.len(), "tout l'audio doit être consommé");
        assert!(!previews.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty(), "des prévisualisations doivent partir");
    }

    /// Racine du bug « Nemotron muet dans l'app » : le micro livre du 48 kHz.
    /// Rééchantillonné chunk par chunk comme le fait la capture, le stream
    /// reconnaît le texte sur la même session que le stream précédent.
    #[test]
    fn native_stream_recognizes_resampled_48k_input() {
        let Some(path) = nemotron_gguf() else { return };
        let samples = load_wav_16k();
        // Simule un micro à 48 kHz (interpolation linéaire ×3).
        let at = |i: usize| samples[i.min(samples.len() - 1)];
        let raw48: Vec<f32> = (0..samples.len() * 3)
            .map(|i| {
                let p = i as f32 / 3.0;
                let idx = p as usize;
                at(idx) + (at(idx + 1) - at(idx)) * (p - idx as f32)
            })
            .collect();
        let mut t = GgufTranscriber::new(&path, false, false, None).unwrap();
        // Tel quel, comme s'il faisait 16 kHz : parole ralentie ×3.
        let raw = feed_all(&mut t, raw48.chunks(480));
        // Comme la capture le fait maintenant.
        let mut ds = crate::audio::Downsampler::new(48000, 16000);
        let fixed: Vec<f32> = raw48.chunks(480).flat_map(|c| ds.push(c)).collect();
        let fixed = feed_all(&mut t, fixed.chunks(160));
        eprintln!("48 kHz brut: {:?} | rééchantillonné: {:?}", raw.text, fixed.text);
        let text = fixed.text.unwrap_or_default();
        assert!(expect_recognized(&text), "texte après rééchantillonnage inattendu: {text:?}");
    }

    /// Nourrit un stream de tous les chunks puis le termine ; retourne son
    /// résultat. Le transcriber reste réutilisable (2e stream, batch…).
    fn feed_all(t: &mut GgufTranscriber, chunks: std::slice::Chunks<'_, f32>) -> NativeStreamOutcome {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
        for c in chunks {
            tx.send(c.to_vec()).unwrap();
        }
        drop(tx);
        t.run_native_stream(
            rx,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            Box::new(|_| {}),
        )
    }
}

/// Aides partagées par les tests moteurs (uniquement en `cfg(test)`).
#[cfg(test)]
pub(crate) mod test_support {
    use std::path::PathBuf;

    /// WAV de test : « Bonjour, c'est un test de dictée Flash STT version
    /// trois. » (TTS, 16 kHz mono, PCM 16 bits).
    pub fn load_wav_16k() -> Vec<f32> {
        let wav_path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../test-assets/test_dictation.wav"));
        let mut reader = hound::WavReader::open(wav_path).unwrap();
        assert_eq!(reader.spec().sample_rate, 16000, "le WAV de test doit être en 16 kHz");
        reader
            .samples::<i16>()
            .map(|s| s.unwrap() as f32 / 32768.0)
            .collect()
    }

    /// Vrai si la transcription contient un mot attendu du WAV de test.
    pub fn expect_recognized(out: &str) -> bool {
        let low = out.to_lowercase();
        ["test", "dictee", "dictée", "flash", "bonjour", "version"]
            .iter()
            .any(|w| low.contains(w))
    }

    /// Le GGUF Nemotron streaming du cache Hugging Face partagé, s'il est là.
    pub fn nemotron_gguf() -> Option<PathBuf> {
        let cache = std::env::var("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(".cache")
            .join("huggingface")
            .join("hub")
            .join("models--handy-computer--nemotron-3.5-asr-streaming-0.6b-gguf");
        let mut gguf = None;
        if let Ok(snap) = std::fs::read_dir(cache.join("snapshots")) {
            for d in snap.flatten() {
                if let Ok(files) = std::fs::read_dir(d.path()) {
                    for f in files.flatten() {
                        if f.file_name().to_string_lossy().ends_with(".gguf") {
                            gguf = Some(f.path());
                        }
                    }
                }
            }
        }
        if gguf.is_none() {
            eprintln!("GGUF Nemotron absent du cache — skippé");
        }
        gguf
    }
}
