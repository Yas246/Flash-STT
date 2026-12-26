//! DictationEngine : orchestre FSM → capture → transcription → insertion.
//!
//! Découplé de l'interface via l'`Emitter` injectable, testable sans UI ni micro
//! (fakes `Transcriber`/`Inserter` en tests).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use crate::platform::insert_direct;
use crate::settings::Settings;
use crate::state::{StateMachine, SystemState};
use crate::transcriber::{Transcriber, TranscribeError};
use crate::vad::EnergyVad;

#[derive(Clone, Debug)]
pub enum EngineEvent {
    State(SystemState),
    Level(f32),
    Done(String),
    Error(String),
    /// La dictée était un ordre : cette app vient d'être ouverte.
    Opened(String),
    /// Demande dite pour être faite, pas écrite.
    Asked(String),
    /// Ordres exécutés : quoi, et ce qui lui est arrivé.
    Acted(String, &'static str),
    /// Le modèle en mémoire a changé.
    Model,
    /// Instantané du texte de prévisualisation : à AFFICHER EN REMPLACEMENT
    /// du précédent (stream natif ou fenêtre batch), jamais à concaténer.
    Preview(String),
    /// Dictée refusée : le modèle choisi n'est pas téléchargé.
    ModelMissing,
}
/// Durée la plus longue d'un essai pendant l'introduction.
/// Silence qui clôt un ordre : 0,6 s.
const REST: usize = 3 * ahead::PAUSE;
/// Silence qui clôt une phrase dans une conversation, en millisecondes.
const TURN: u32 = 1100;
const REHEARSAL: Duration = Duration::from_secs(20);
pub type EscapeHook = Arc<dyn Fn(bool) + Send + Sync>;
pub type Emitter = Arc<dyn Fn(EngineEvent) + Send + Sync>;
pub type TranscriberFactory = Arc<dyn Fn(&Settings) -> Result<Box<dyn Transcriber>, String> + Send + Sync>;

pub trait Inserter: Send + Sync {
    /// `waited` : le temps déjà passé depuis l'arrêt de l'enregistrement.
    fn insert(&self, text: &str, waited: Duration) -> Result<(), String>;
}

/// Cadence du thread qui surveille l'enregistrement.
const TICK: Duration = Duration::from_millis(50);

pub struct SystemInserter {
    settings: Arc<RwLock<Settings>>,
}

impl SystemInserter {
    pub fn new(settings: Arc<RwLock<Settings>>) -> Self {
        Self { settings }
    }
}

impl Inserter for SystemInserter {
    fn insert(&self, text: &str, waited: Duration) -> Result<(), String> {
        use crate::settings::InsertionMode;
        let (mode, delay, restore) = {
            let s = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.insertion_mode, s.insert_delay_ms, s.restore_clipboard)
        };
        // Le délai laisse relâcher le raccourci : la transcription compte.
        std::thread::sleep(Duration::from_millis(u64::from(delay)).saturating_sub(waited));
        // Frappe refusée par le système (macOS sans l'accord Accessibilité) :
        // le texte part au presse-papier, il n'est jamais perdu.
        if mode != InsertionMode::ClipboardOnly && !crate::platform::can_type() {
            crate::clipboard::copy(text)?;
            return Err(crate::platform::TYPING_BLOCKED.into());
        }
        match mode {
            InsertionMode::Direct => insert_direct(text),
            InsertionMode::ClipboardOnly => crate::clipboard::copy(text),
            InsertionMode::ClipboardPaste => {
                let prev = crate::clipboard::save();
                crate::clipboard::copy(text)?;
                crate::platform::paste_clipboard()?;
                if restore {
                    // Laisse l'app cible consommer le collage avant de restaurer.
                    std::thread::sleep(Duration::from_millis(250));
                    crate::clipboard::restore(prev);
                }
                Ok(())
            }
        }
    }
}

struct ActiveSession {
    capture: AudioCapture,
    vad: EnergyVad,
    last_rms: f32,
    saw_speech: bool,
    vad_enabled: bool,
    started_at: std::time::Instant,
    /// Tout ce qui a été capté, à 16 kHz.
    heard: Arc<Mutex<Vec<f32>>>,
    ahead: Arc<Mutex<Ahead>>,
    partial_at: std::time::Instant,
    /// Streaming natif (Nemotron GGUF cache-aware) : présent quand le modèle
    /// consomme l'audio en direct, absent pour un modèle batch (Whisper).
    stream: Option<NativeStream>,
}

/// Worker de streaming natif d'une dictée. Il possède le transcriber jusqu'à
/// la fin du stream, puis le rend au cache AVANT de publier son résultat.
struct NativeStream {
    /// Chunks 16 kHz du callback audio.
    tx: std::sync::mpsc::Sender<Vec<f32>>,
    stop: Arc<AtomicBool>,
    /// Texte final déposé par le worker.
    result: Arc<Mutex<Option<String>>>,
    /// Dernier aperçu.
    seen: Arc<Mutex<String>>,
    /// Échantillons consommés par le modèle (renseigné en fin de worker).
    fed: Arc<AtomicUsize>,
    _worker: std::thread::JoinHandle<()>,
}

use crate::ahead::{self, Ahead};
use crate::audio::AudioCapture;
use crate::command::{self, App, Order};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct DictationEngine {
    fsm: Arc<StateMachine>,
    settings: Arc<RwLock<Settings>>,
    model_dir: PathBuf,
    emitter: Emitter,
    transcriber_factory: TranscriberFactory,
    inserter: Arc<dyn Inserter>,
    session: Arc<Mutex<Option<ActiveSession>>>,
    transcriber: Arc<Mutex<Option<Box<dyn Transcriber>>>>,
    loaded_model: Arc<Mutex<String>>,
    history: Option<Arc<crate::history::HistoryStore>>,
    last_duration: Mutex<u64>,
    /// Les apps que la voix peut ouvrir, et quand la liste a été faite.
    apps: RwLock<(Vec<App>, Option<std::time::Instant>)>,
    /// Introduction : le texte s'affiche dans la fenêtre, rien n'est collé.
    rehearsing: AtomicBool,
    /// Ce qui est dit est une demande à exécuter.
    asking: AtomicBool,
    /// Quelqu'un pilote en ce moment : rien ne s'exécute à côté de lui.
    piloted: RwLock<Option<Arc<dyn Fn() -> bool + Send + Sync>>>,
    /// Un ordre a arrêté l'enregistrement tout seul, à ce moment.
    obeyed_at: Mutex<Option<std::time::Instant>>,
    /// Moment du dernier arrêt d'enregistrement.
    stopped_at: Mutex<std::time::Instant>,
    last_used: Mutex<std::time::Instant>,
    /// Capture globale d'Échap (`true` : début d'enregistrement, `false` :
    /// fin). Conditionnelle, pour ne pas voler Échap au reste du système.
    escape_hook: RwLock<Option<EscapeHook>>,
    /// Workers de streaming natif qui n'ont pas encore rendu le transcriber
    /// au cache (dictée annulée juste avant un redémarrage).
    stream_workers: AtomicUsize,
    /// Jeton d'annulation de l'inférence batch en cours, publié par le worker
    /// juste avant `transcribe` : le timeout l'utilise pour l'interrompre.
    inflight_cancel: Arc<Mutex<Option<transcribe_cpp::CancelToken>>>,
    /// Dossier de la collecte de données (opt-in, voir `collect.rs`).
    collect_dir: RwLock<Option<PathBuf>>,
}

impl DictationEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fsm: Arc<StateMachine>,
        settings: Arc<RwLock<Settings>>,
        model_dir: PathBuf,
        emitter: Emitter,
        transcriber_factory: TranscriberFactory,
        inserter: Arc<dyn Inserter>,
        history: Option<Arc<crate::history::HistoryStore>>,
    ) -> Arc<Self> {
        let engine = Arc::new(Self {
            fsm,
            settings,
            model_dir,
            emitter,
            transcriber_factory,
            inserter,
            session: Arc::new(Mutex::new(None)),
            transcriber: Arc::new(Mutex::new(None)),
            loaded_model: Arc::new(Mutex::new(String::new())),
            history,
            last_duration: Mutex::new(0),
            apps: RwLock::default(),
            rehearsing: AtomicBool::new(false),
            asking: AtomicBool::new(false),
            piloted: RwLock::default(),
            obeyed_at: Mutex::default(),
            stopped_at: Mutex::new(std::time::Instant::now()),
            last_used: Mutex::new(std::time::Instant::now()),
            escape_hook: RwLock::new(None),
            stream_workers: AtomicUsize::new(0),
            inflight_cancel: Arc::new(Mutex::new(None)),
            collect_dir: RwLock::new(None),
        });
        let emitter2 = engine.emitter.clone();
        engine.fsm.set_observer(Box::new(move |s| {
            emitter2(EngineEvent::State(s));
        }));
        (engine.emitter)(EngineEvent::State(engine.fsm.state()));

        // Watcher de déchargement auto : si le modèle est chargé mais inutilisé
        // depuis X minutes, on le décharge pour libérer la mémoire.
        let me = Arc::clone(&engine);
        std::thread::Builder::new()
            .name("unload-watcher".into())
            .spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(30));
                let minutes = me.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).auto_unload_minutes;
                if minutes == 0 {
                    continue;
                }
                // Activité en cours (enregistrement, transcription, session,
                // stream natif) : on ne décharge jamais, et l'inactivité ne
                // commence à compter qu'à la FIN de l'activité.
                let busy = me.fsm.state() != SystemState::Idle
                    || me.stream_workers.load(Ordering::Relaxed) > 0;
                if busy {
                    *me.last_used.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = std::time::Instant::now();
                    continue;
                }
                let idle = me.last_used.lock().unwrap_or_else(std::sync::PoisonError::into_inner).elapsed();
                let loaded = {
                    let name = me.loaded_model.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    !name.is_empty()
                };
                if loaded && idle >= std::time::Duration::from_secs(minutes as u64 * 60) {
                    log::info!("auto-unload : modèle déchargé après {minutes} min d'inactivité");
                    me.unload_model();
                    (me.emitter)(EngineEvent::State(me.fsm.state()));
                    (me.emitter)(EngineEvent::Model);
                }
            })
            .ok();
        engine
    }

    pub fn state(&self) -> SystemState {
        self.fsm.state()
    }

    /// État Paused immédiat (l'unload lourde tourne dans un thread côté appelant).
    pub fn mark_paused(&self) {
        self.fsm.force_state(SystemState::Paused, "system paused");
        (self.emitter)(EngineEvent::State(SystemState::Paused));
    }

    /// État Idle immédiat (le rechargement du modèle reste lazy).
    pub fn mark_resumed(&self) {
        self.fsm.force_state(SystemState::Idle, "system resumed");
        (self.emitter)(EngineEvent::State(SystemState::Idle));
    }

    pub fn is_paused(&self) -> bool {
        self.fsm.state() == SystemState::Paused
    }

    /// L'inserter partagé (réinsérer depuis l'historique).
    pub fn inserter(&self) -> Arc<dyn Inserter> {
        Arc::clone(&self.inserter)
    }

    /// Démarre le worker de streaming natif si le modèle chargé le supporte
    /// (Nemotron GGUF) : le transcriber lui est confié pour toute la dictée,
    /// l'audio lui arrive par le canal, les prévisualisations partent en
    /// direct. `None` pour un modèle batch (Whisper) : chemin batch classique.
    fn begin_native_stream(self: &Arc<Self>) -> Option<NativeStream> {
        let mut taken = None;
        let deadline = std::time::Instant::now() + Duration::from_millis(1500);
        loop {
            let mut guard = self.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let native = guard.as_ref().map(|t| t.supports_native_streaming()).unwrap_or(false);
            if native {
                taken = guard.take();
                break;
            }
            // Modèle batch dans le cache, ou personne ne doit le rendre.
            let worker_pending = self.stream_workers.load(Ordering::Relaxed) > 0;
            if guard.is_some() || !worker_pending || std::time::Instant::now() > deadline {
                break;
            }
            // Un worker précédent (dictée annulée) est en train de le rendre.
            drop(guard);
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut taken = taken?;

        let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);
        let result = Arc::new(Mutex::new(None));
        let result_worker = Arc::clone(&result);
        let seen = Arc::new(Mutex::new(String::new()));
        let seen_worker = Arc::clone(&seen);
        let fed = Arc::new(AtomicUsize::new(0));
        let fed_worker = Arc::clone(&fed);
        self.stream_workers.fetch_add(1, Ordering::Relaxed);
        let emitter = self.emitter.clone();
        let cache = Arc::clone(&self.transcriber);
        let me = Arc::clone(self);
        let worker = std::thread::Builder::new()
            .name("native-stream".into())
            .spawn(move || {
                let out = taken.run_native_stream(
                    rx,
                    stop_worker,
                    Box::new(move |text| {
                        seen_worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone_from(&text);
                        (emitter)(EngineEvent::Preview(text));
                    }),
                );
                // Rend le transcriber au cache AVANT de publier le résultat :
                // qui voit le résultat peut aussitôt s'en servir (repli batch).
                {
                    let mut g = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if g.is_none() {
                        *g = Some(taken);
                    }
                }
                me.stream_workers.fetch_sub(1, Ordering::Relaxed);
                fed_worker.store(out.fed_samples, Ordering::Relaxed);
                *result_worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(out.text.unwrap_or_default());
            })
            .expect("thread native-stream");
        Some(NativeStream { tx, stop, result, seen, fed, _worker: worker })
    }

    pub fn request_start(self: &Arc<Self>) -> Result<(), String> {
        // Modèle absent (ex. Small par défaut, jamais téléchargé) : ne pas
        // faire parler l'utilisateur pour rien, on l'envoie le télécharger.
        let model = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
        if !self.model_installed(&model) {
            crate::sounds::play(crate::sounds::SoundKind::Reject);
            (self.emitter)(EngineEvent::ModelMissing);
            return Err(format!("Modèle non téléchargé : {model}"));
        }
        if !self.fsm.try_transition(SystemState::Recording) {
            let msg = format!("Occupé ({})", self.fsm.state().as_str());
            (self.emitter)(EngineEvent::Error(msg.clone()));
            crate::sounds::play(crate::sounds::SoundKind::Reject);
            return Err(msg);
        }
        let device = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).audio_device.clone();
        // Streaming natif : le modèle consomme l'audio en direct et émet les
        // prévisualisations. Démarré AVANT la capture pour ne rien rater du
        // début de la dictée.
        let stream = self.begin_native_stream();
        let stream_tx = stream.as_ref().map(|s| s.tx.clone());
        let level_emitter = self.emitter.clone();
        let session_for_cb = self.session.clone();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let heard_cb = Arc::clone(&heard);
        if stream.is_none() {
            self.preload();
        }
        self.learn_apps();
        match AudioCapture::start(
            move |lvl, chunk| {
                (level_emitter)(EngineEvent::Level(lvl));
                // `chunk` arrive à 16 kHz quel que soit le micro (voir audio.rs).
                if let Some(tx) = &stream_tx {
                    let _ = tx.send(chunk.to_vec());
                }
                heard_cb.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend_from_slice(chunk);
                if let Some(sess) = session_for_cb.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_mut() {
                    sess.last_rms = lvl;
                }
            },
            Some(device),
        ) {
            Ok(capture) => {
                self.chime(crate::sounds::SoundKind::Start);
                let s = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                // On répond plus vite dans une conversation.
                let silence = if self.asking() { s.silence_duration_ms.min(TURN) } else { s.silence_duration_ms };
                let vad = EnergyVad::new(s.vad_threshold, (silence / TICK.as_millis() as u32).max(1));
                *self.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ActiveSession {
                    capture,
                    vad,
                    last_rms: 0.0,
                    saw_speech: false,
                    vad_enabled: s.record_mode == crate::settings::RecordMode::Vad || self.rehearsing() || self.asking(),
                    started_at: std::time::Instant::now(),
                    heard,
                    ahead: Arc::default(),
                    partial_at: std::time::Instant::now(),
                    stream,
                });
                // Le watcher gère la prévisualisation batch + l'auto-stop VAD.
                self.spawn_vad_watcher();
                self.capture_escape(true);
                Ok(())
            }
            Err(e) => {
                // Pas de micro : le worker conclut et rend le transcriber.
                if let Some(s) = stream {
                    s.stop.store(true, Ordering::Relaxed);
                }
                self.fsm.force_state(SystemState::Idle, "capture failed");
                (self.emitter)(EngineEvent::Error(e.clone()));
                Err(e)
            }
        }
    }

    pub fn request_stop(self: &Arc<Self>) -> Result<(), String> {
        self.capture_escape(false);
        let session = self.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        let Some(mut session) = session else {
            return Err("Aucun enregistrement en cours".into());
        };
        *self.last_duration.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = session.started_at.elapsed().as_millis() as u64;
        *self.stopped_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = std::time::Instant::now();
        // Streaming natif : le worker a l'audio en direct. On l'arrête et sa
        // conclusion part dans un thread, le caller n'attend pas.
        if let Some(stream) = session.stream.take() {
            let _ = session.capture.stop();
            let audio = std::mem::take(&mut *session.heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
            self.chime(crate::sounds::SoundKind::Stop);
            if !self.fsm.try_transition(SystemState::Transcribing) {
                stream.stop.store(true, Ordering::Relaxed);
                return Err("État invalide pour stop".into());
            }
            let me = Arc::clone(self);
            std::thread::spawn(move || {
                let text = me.end_native_stream(stream, &audio);
                if let Err(e) = me.finish_dictation(text, &audio) {
                    log::warn!("Streaming insert failed: {e}");
                }
            });
            return Ok(());
        }
        self.chime(crate::sounds::SoundKind::Stop);
        if !self.fsm.try_transition(SystemState::Transcribing) {
            return Err("État invalide pour stop".into());
        }
        let _ = session.capture.stop();
        let audio = std::mem::take(&mut *session.heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        let limit = ahead::hush(self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).vad_threshold);
        self.finish_ahead(&session.ahead, &audio, limit).map(|_| ())
    }

    /// Conclut une dictée batch : le texte déjà prêt s'il couvre tout, sinon
    /// seulement ce qu'il reste à lire.
    fn finish_ahead(&self, ahead: &Mutex<Ahead>, audio: &[f32], limit: f32) -> Result<String, String> {
        let useful = {
            let mut a = ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            a.close();
            a.take_useful(audio, limit)
        };
        match useful {
            Some(worker) => {
                let _ = worker.join();
            }
            // Un aperçu en cours ne sert plus : il libère le modèle.
            None => self.cancel_inference(),
        }
        let (ready, from, done) = {
            let a = ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (a.complete(audio, limit), a.from().min(audio.len()), a.done().to_string())
        };
        if let Some(text) = ready {
            log::info!("texte prêt à l'arrêt");
            return self.finish_dictation(text, audio);
        }
        if from == 0 {
            return self.transcribe_and_insert(audio);
        }
        // Le début est acquis : un échec sur la fin ne le fait pas perdre.
        let rest = self.transcribe_final(&audio[from..]).unwrap_or_default();
        self.finish_dictation(ahead::join(&done, &rest), audio)
    }

    fn cancel_inference(&self) {
        if let Some(tok) = self.inflight_cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            tok.cancel();
        }
    }

    /// Charge le modèle pendant que la personne parle, s'il avait été déchargé.
    fn preload(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let settings = me.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            if let Err(e) = me.ensure_loaded(&settings) {
                log::warn!("chargement anticipé : {e}");
            }
        });
    }

    /// Transcrit `audio` en marge de l'enregistrement (aperçu ou avance).
    /// `None` si la dictée s'est terminée entre-temps ou si le modèle échoue.
    fn transcribe_aside(&self, ahead: &Mutex<Ahead>, audio: &[f32]) -> Option<String> {
        let settings = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let mut guard = match self.ensure_loaded(&settings) {
            Ok(g) => g,
            Err(e) => {
                log::warn!("aperçu : chargement impossible : {e}");
                return None;
            }
        };
        let t = guard.as_mut()?;
        // Nemotron ONNX accumule ce qu'on lui donne : un passage de plus
        // fausserait son texte final.
        if t.is_streaming() || ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner).closed() {
            return None;
        }
        let audio = ahead::voiced(audio, settings.vad_threshold);
        cancellable(&self.inflight_cancel, t.as_mut(), |t| t.transcribe(audio)).ok()
    }

    /// Échap pendant l'enregistrement : jette la session SANS transcrire ni
    /// insérer, retour direct à Idle.
    pub fn request_cancel(&self) -> Result<(), String> {
        self.capture_escape(false);
        let session = self.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        let Some(mut session) = session else {
            return Err("Aucun enregistrement en cours".into());
        };
        session.ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner).close();
        self.cancel_inference();
        // Streaming natif : stoppe le worker (il conclut et rend le modèle au
        // cache), le résultat est jeté, on annule.
        if let Some(stream) = session.stream.take() {
            stream.stop.store(true, Ordering::Relaxed);
        }
        let _ = session.capture.stop();
        self.fsm.force_state(SystemState::Idle, "cancelled");
        self.chime(crate::sounds::SoundKind::Stop);
        (self.emitter)(EngineEvent::Done(String::new()));
        log::info!("Enregistrement annulé (Échap)");
        Ok(())
    }

    /// Le modèle `id` est-il sur le disque ?
    pub fn model_installed(&self, id: &str) -> bool {
        crate::models::is_installed(&self.model_dir, id)
    }

    pub fn set_collect_dir(&self, dir: PathBuf) {
        *self.collect_dir.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dir);
    }

    pub fn set_piloted(&self, check: Arc<dyn Fn() -> bool + Send + Sync>) {
        *self.piloted.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(check);
    }

    /// Quand le micro s'est ouvert pour la phrase qui vient de finir.
    pub fn phrase_began(&self) -> std::time::Instant {
        let ended = *self.stopped_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let lasted = *self.last_duration.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        ended.checked_sub(Duration::from_millis(lasted)).unwrap_or(ended)
    }

    pub fn set_escape_hook(&self, hook: EscapeHook) {
        *self.escape_hook.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(hook);
    }

    /// Prend ou rend la capture globale d'Échap (tous les chemins de début et
    /// de fin : bouton, raccourci, VAD, durée max, annulation).
    fn capture_escape(&self, on: bool) {
        let hook = self.escape_hook.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        if let Some(hook) = hook {
            hook(on);
        }
    }

    /// Transcrit un buffer (fichier audio) sans insertion ni historique.
    /// Refusé si une dictée est en cours (anti-concurrence FSM).
    pub fn transcribe_samples(&self, samples: &[f32]) -> Result<String, String> {
        let model = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
        if !self.model_installed(&model) {
            (self.emitter)(EngineEvent::ModelMissing);
            return Err(format!("Modèle non téléchargé : {model}"));
        }
        if !self.fsm.try_transition(SystemState::Transcribing) {
            return Err(format!("Occupé ({})", self.fsm.state().as_str()));
        }
        let settings = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        drop(self.ensure_loaded(&settings)?);
        let samples = ahead::voiced(samples, settings.vad_threshold);
        // Pas de limite sur l'inférence : une longue dictée demande un long
        // calcul. La limite utilisateur porte sur l'ENREGISTREMENT
        // (max_recording_s, appliquée par le watcher).
        let timeout: Option<Duration> = None;
        let owned = samples.to_vec();
        let cache = Arc::clone(&self.transcriber);
        let fallback_factory = Arc::clone(&self.transcriber_factory);
        let settings_for_fb = settings.clone();
        let inflight = Arc::clone(&self.inflight_cancel);
        let result = run_with_timeout(timeout, move || {
            let mut guard = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match guard.as_mut() {
                Some(t) => cancellable(&inflight, t.as_mut(), |t| t.transcribe(&owned)),
                None => match (fallback_factory)(&settings_for_fb) {
                    Ok(mut t) => {
                        let r = cancellable(&inflight, t.as_mut(), |t| t.transcribe(&owned));
                        *guard = Some(t);
                        r
                    }
                    Err(e) => Err(TranscribeError::Load(e)),
                },
            }
        });
        let text = match result {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => {
                let m = e.to_string();
                self.fsm.force_state(SystemState::Idle, "file transcribe error");
                (self.emitter)(EngineEvent::Error(m.clone()));
                return Err(m);
            }
            Err(fail) => {
                let m = self.on_run_failure(fail);
                self.fsm.force_state(SystemState::Idle, "timeout");
                (self.emitter)(EngineEvent::Error(m.clone()));
                return Err(m);
            }
        };
        self.fsm.force_state(SystemState::Idle, "file done");
        Ok(text)
    }

    pub fn transcribe_and_insert(&self, samples: &[f32]) -> Result<String, String> {
        let text = self.transcribe_final(samples)?;
        self.finish_dictation(text, samples)
    }

    fn transcribe_final(&self, samples: &[f32]) -> Result<String, String> {
        if samples.is_empty() {
            let msg = "Aucun audio capturé".to_string();
            self.fsm.force_state(SystemState::Idle, "empty audio");
            (self.emitter)(EngineEvent::Error(msg.clone()));
            return Err(msg);
        }
        let settings = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        drop(self.ensure_loaded(&settings)?);
        let samples = ahead::voiced(samples, settings.vad_threshold);
        // Pas de limite sur l'inférence : une longue dictée demande un long
        // calcul. La limite utilisateur porte sur l'ENREGISTREMENT
        // (max_recording_s, appliquée par le watcher).
        let timeout: Option<Duration> = None;
        let owned = samples.to_vec();
        let cache = self.transcriber.clone();
        let fallback_factory = self.transcriber_factory.clone();
        let settings_for_fb = settings.clone();
        let inflight = Arc::clone(&self.inflight_cancel);
        let result = run_with_timeout(timeout, move || {
            let mut guard = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match guard.as_mut() {
                Some(t) => {
                    // Modèle streaming : la finale est le flush du texte accumulé
                    // (les partiels ont déjà alimenté le modèle).
                    if t.is_streaming() {
                        Ok(t.flush().unwrap_or_default())
                    } else {
                        cancellable(&inflight, t.as_mut(), |t| t.transcribe(&owned))
                    }
                }
                None => {
                    match (fallback_factory)(&settings_for_fb) {
                        Ok(mut t) => {
                            let r = cancellable(&inflight, t.as_mut(), |t| t.transcribe(&owned));
                            *guard = Some(t);
                            r
                        }
                        Err(e) => Err(TranscribeError::Load(e)),
                    }
                }
            }
        });
        let text = match result {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => {
                let m = e.to_string();
                log::warn!("Transcription failed: {m}");
                self.fsm.force_state(SystemState::Idle, "transcribe error");
                (self.emitter)(EngineEvent::Error(m.clone()));
                return Err(m);
            }
            Err(fail) => {
                let m = self.on_run_failure(fail);
                log::warn!("Transcription failed: {m}");
                self.fsm.force_state(SystemState::Idle, "timeout");
                (self.emitter)(EngineEvent::Error(m.clone()));
                return Err(m);
            }
        };
        Ok(text)
    }

    /// Fin commune d'une dictée (batch ou stream natif) : insère le texte,
    /// ou signale le silence, remet la FSM à Idle, joue le son, écrit
    /// l'historique et, si la collecte est activée, conserve la paire
    /// audio/texte (`audio` : la dictée complète à 16 kHz).
    fn finish_dictation(&self, text: String, audio: &[f32]) -> Result<String, String> {
        // « ... » n'est pas un texte.
        let text = if text.chars().any(char::is_alphanumeric) { text } else { String::new() };
        if text.is_empty() {
            self.fsm.force_state(SystemState::Idle, "silence");
            if self.asking() {
                (self.emitter)(EngineEvent::Asked(String::new()));
                return Ok(String::new());
            }
            (self.emitter)(EngineEvent::Done(String::new()));
            return Ok(String::new());
        }
        if let Some(all) = self.order(&text) {
            let done = crate::platform::carry_out(&all);
            self.fsm.force_state(SystemState::Idle, "order");
            return match done {
                Ok((what, how)) => {
                    log::info!("{} ordre(s) exécuté(s) {} ms après l'arrêt", all.len(), self.stopped_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner).elapsed().as_millis());
                    crate::sounds::play(crate::sounds::SoundKind::Done);
                    (self.emitter)(match all.into_iter().next_back() {
                        Some(Order::Open(app)) => EngineEvent::Opened(app.name),
                        _ => EngineEvent::Acted(what, how),
                    });
                    Ok(String::new())
                }
                Err(e) => {
                    (self.emitter)(EngineEvent::Error(e.clone()));
                    Err(e)
                }
            };
        }
        if self.asking() {
            self.fsm.force_state(SystemState::Idle, "asked");
            (self.emitter)(EngineEvent::Asked(text));
            return Ok(String::new());
        }
        let waited = self.stopped_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner).elapsed();
        let placed = if self.rehearsing.load(Ordering::Acquire) { Ok(()) } else { self.inserter.insert(&text, waited) };
        match placed {
            Ok(()) => {
                log::info!("texte écrit {} ms après l'arrêt", self.stopped_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner).elapsed().as_millis());
                self.fsm.force_state(SystemState::Idle, "done");
                crate::sounds::play(crate::sounds::SoundKind::Done);
                if let Some(h) = &self.history {
                    let model = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
                    let dur = *self.last_duration.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Err(e) = h.insert(&text, dur, &model) {
                        log::warn!("History insert failed: {e}");
                    }
                }
                self.collect(&text, audio);
                (self.emitter)(EngineEvent::Done(text.clone()));
                Ok(text)
            }
            Err(e) => {
                self.fsm.force_state(SystemState::Idle, "insert failed");
                (self.emitter)(EngineEvent::Error(e.clone()));
                Err(e)
            }
        }
    }

    /// Refait la liste des apps en tâche de fond si elle date.
    pub fn learn_apps(self: &Arc<Self>) {
        let fresh = self.apps.read().unwrap_or_else(std::sync::PoisonError::into_inner).1.is_some_and(|t| t.elapsed() < Duration::from_secs(300));
        if fresh || !self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).voice_commands {
            return;
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let apps = crate::platform::list_apps();
            log::info!("{} apps à ouvrir à la voix", apps.len());
            *me.apps.write().unwrap_or_else(std::sync::PoisonError::into_inner) = (apps, Some(std::time::Instant::now()));
        });
    }

    /// Ce que `text` demande de faire, si les ordres sont activés.
    fn order(&self, text: &str) -> Option<Vec<Order>> {
        if !self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).voice_commands {
            return None;
        }
        // Un ordre direct (« entrée », « clique sur Envoyer ») passerait à côté
        // de l'accord que le garde-fou est en train de demander.
        if self.asking() && self.piloted.read().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|p| p()) {
            return None;
        }
        let all = command::orders(text, &self.apps.read().unwrap_or_else(std::sync::PoisonError::into_inner).0)?;
        // L'essai de l'introduction n'apprend qu'à ouvrir une app.
        (!self.rehearsing() || matches!(all[..], [Order::Open(_)])).then_some(all)
    }

    /// Un ordre complet vient-il d'être dit ? On n'attend pas le raccourci.
    fn ordered(&self, sess: &ActiveSession) -> bool {
        let limit = ahead::hush(self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).vad_threshold);
        let heard = sess.heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let said = match &sess.stream {
            // Le modèle continu peut encore ajouter un mot : une vraie pause.
            Some(s) if heard.len() > 2 * ahead::PAUSE && ahead::quiet(&heard[heard.len() - 2 * ahead::PAUSE..], limit) => {
                Some(s.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone())
            }
            Some(_) => None,
            None => sess.ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner).complete(&heard, limit),
        };
        // Une vraie pause : « ouvre Notes » est peut-être suivi de « et écris… ».
        heard.len() > REST
            && ahead::quiet(&heard[heard.len() - REST..], limit)
            && said.and_then(|t| self.order(&t)).is_some_and(|all| !all.last().is_some_and(Order::open_ended))
    }

    pub fn rehearse(&self, on: bool) {
        self.rehearsing.store(on, Ordering::Release);
    }

    /// La prochaine dictée est une demande, ou redevient du texte.
    pub fn ask(&self, on: bool) {
        self.asking.store(on, Ordering::Release);
    }

    /// En conversation, le micro se rouvre après chaque phrase : seuls le début
    /// et la fin de la conversation s'entendent.
    fn chime(&self, kind: crate::sounds::SoundKind) {
        if !self.asking() {
            crate::sounds::play(kind);
        }
    }

    fn asking(&self) -> bool {
        self.asking.load(Ordering::Acquire)
    }

    pub fn rehearsing(&self) -> bool {
        self.rehearsing.load(Ordering::Acquire)
    }

    /// Arrêt sans appui : l'appui qui arrive juste après ne relance rien.
    fn stop_alone(self: &Arc<Self>, guard: std::sync::MutexGuard<'_, Option<ActiveSession>>) {
        *self.obeyed_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(std::time::Instant::now());
        drop(guard);
        let _ = self.request_stop();
    }

    /// L'enregistrement vient de s'arrêter tout seul : l'appui
    /// destiné à l'arrêter ne doit pas en commencer un autre.
    pub fn just_obeyed(&self) -> bool {
        self.obeyed_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some_and(|t| t.elapsed() < Duration::from_millis(1200))
    }

    /// Collecte de données (opt-in) : conserve la paire audio/texte de la
    /// dictée, en tâche de fond (≈ 1 Mo pour 30 s, ne retarde rien).
    fn collect(&self, text: &str, audio: &[f32]) {
        let s = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !s.data_collection || audio.is_empty() {
            return;
        }
        let Some(dir) = self.collect_dir.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone() else {
            return;
        };
        let (text, audio) = (text.to_string(), audio.to_vec());
        let (model, language, contributor) = (s.model_name.clone(), s.language.clone(), s.collect_contributor.clone());
        drop(s);
        std::thread::spawn(move || {
            let sample = crate::collect::Sample {
                audio: &audio,
                text: &text,
                model: &model,
                language: &language,
                contributor: &contributor,
            };
            match crate::collect::save(&dir, &sample) {
                Ok(Some(id)) => log::info!("collecte : paire {id} enregistrée"),
                Ok(None) => {}
                Err(e) => log::warn!("collecte : enregistrement impossible : {e}"),
            }
        });
    }

    /// Termine une dictée en streaming natif et renvoie son texte final.
    /// Bloquant mais court : attend la conclusion du worker, puis, s'il n'a
    /// pas traité toute la dictée ou n'a rien produit, re-transcrit l'audio
    /// complet en batch, une dictée n'est jamais perdue.
    fn end_native_stream(&self, stream: NativeStream, audio: &[f32]) -> String {
        stream.stop.store(true, Ordering::Relaxed);
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut text = String::new();
        loop {
            if let Some(t) = stream.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
                text = t;
                break;
            }
            if std::time::Instant::now() > deadline {
                log::warn!("stream natif sans résultat sous 15 s, repli batch");
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Tolérance de 100 ms : les premiers chunks précèdent la session.
        let fed = stream.fed.load(Ordering::Relaxed);
        if !text.trim().is_empty() && fed + 1600 >= audio.len() {
            return text;
        }
        log::info!(
            "repli batch : le stream a rendu {} caractère(s) pour {fed}/{} échantillons",
            text.chars().count(),
            audio.len()
        );
        if audio.is_empty() {
            return text;
        }
        // Diagnostic sur demande seulement : l'audio de la dictée en WAV.
        if std::env::var_os("FLASHSTT_DUMP_FALLBACK").is_some() {
            let path = std::env::temp_dir().join("flashstt_fallback_dump.wav");
            match std::fs::write(&path, crate::audio::pcm16_wav(audio, 16000)) {
                Ok(()) => log::info!("audio du repli écrit dans {}", path.display()),
                Err(e) => log::warn!("écriture de l'audio du repli impossible : {e}"),
            }
        }
        // Le worker a rendu le transcriber avant de publier son résultat.
        let fallback = {
            let mut guard = self.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match guard.as_mut() {
                Some(t) => t.transcribe(audio),
                None => {
                    log::warn!("repli batch impossible : aucun modèle en cache");
                    return text;
                }
            }
        };
        match fallback {
            Ok(t) => t,
            Err(e) => {
                log::warn!("repli batch échoué : {e}");
                text
            }
        }
    }

    /// Transcrit une tranche de session (mode Session) avec le modèle en
    /// cache, sans toucher à la FSM ni insérer de texte.
    pub fn transcribe_chunk(&self, samples: &[f32]) -> Result<Vec<crate::transcriber::TimedText>, String> {
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let settings = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let mut guard = self.ensure_loaded(&settings)?;
        let t = guard.as_mut().ok_or("aucun modèle chargé")?;
        t.transcribe_timed(samples).map_err(|e| e.to_string())
    }

    /// FSM partagée (le mode Session y réserve l'état `Session`).
    pub fn fsm(&self) -> Arc<StateMachine> {
        Arc::clone(&self.fsm)
    }

    /// Cache du modèle : charge au besoin (1re dictée) ou recharge si le
    /// modèle configuré a changé. Retourne le transcriber sous lock.
    fn ensure_loaded(
        &self,
        settings: &Settings,
    ) -> Result<std::sync::MutexGuard<'_, Option<Box<dyn Transcriber>>>, String> {
        let mut guard = self.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let want = settings.model_name.clone();
        if guard.is_none() || *self.loaded_model.lock().unwrap_or_else(std::sync::PoisonError::into_inner) != want {
            let t = (self.transcriber_factory)(settings)?;
            *guard = Some(t);
            *self.loaded_model.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = want.clone();
            (self.emitter)(EngineEvent::Model);
        }
        *self.last_used.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = std::time::Instant::now();
        Ok(guard)
    }

    /// Force le rechargement du modèle configuré (changement depuis l'UI).
    pub fn reload_model(&self) -> Result<String, String> {
        let settings = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        {
            let mut g = self.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            *g = None; // décharge l'ancien
        }
        let name = {
            let _g = self.ensure_loaded(&settings)?;
            settings.model_name.clone()
        };
        Ok(name)
    }

    /// Traduit l'échec d'un run en message ; sur timeout, annule l'inférence
    /// en cours pour libérer le modèle.
    fn on_run_failure(&self, fail: RunFailure) -> String {
        match fail {
            RunFailure::Timeout => {
                if let Some(tok) = self.inflight_cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
                    tok.cancel();
                    log::warn!("timeout : annulation de l'inférence en cours");
                }
                "Timeout d'inférence".into()
            }
            RunFailure::Crashed => "Le moteur de transcription a planté".into(),
        }
    }

    /// Avant de quitter : interrompt le calcul en cours et libère le modèle.
    pub fn shut_down(&self) {
        self.cancel_inference();
        self.unload_model();
    }

    /// Décharge le modèle (libère la mémoire).
    pub fn unload_model(&self) {
        let mut g = self.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *g = None;
        *self.loaded_model.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = String::new();
    }

    /// Transcrit ce qui est déjà dit, sans attendre l'arrêt.
    fn read_along(
        self: &Arc<Self>,
        heard: &Mutex<Vec<f32>>,
        ahead: &Arc<Mutex<Ahead>>,
        saw_speech: bool,
        partial_at: &mut std::time::Instant,
    ) {
        let (preview, limit) = {
            let s = self.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.partial_preview, ahead::hush(s.vad_threshold))
        };
        let heard = heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut a = ahead.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let pause = a.due(&heard, limit);
        let late = preview && saw_speech && partial_at.elapsed().as_millis() > 2000 && heard.len() > a.from() + 48_000;
        if !pause && !late {
            return;
        }
        // Le modèle est pris (aperçu précédent, chargement) : au prochain tour.
        if self.transcriber.try_lock().is_err() {
            return;
        }
        let (from, upto) = (a.from(), heard.len());
        // Un aperçu tient dans une fenêtre de Whisper ; l'avance lit tout.
        let start = if pause { from } else { from.max(upto.saturating_sub(28 * 16_000)) };
        let clip = heard[start..].to_vec();
        drop(heard);
        *partial_at = std::time::Instant::now();
        let (me, shared) = (Arc::clone(self), Arc::clone(ahead));
        let worker = std::thread::spawn(move || {
            let Some(text) = me.transcribe_aside(&shared, &clip) else { return };
            let (so_far, live) = {
                let mut a = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let so_far = ahead::join(a.done(), &crate::postprocess::clean_partial(&text));
                if pause {
                    a.store(upto, text);
                }
                (a.steady(so_far), !a.closed())
            };
            if preview && live && !so_far.is_empty() {
                (me.emitter)(EngineEvent::Preview(so_far));
            }
        });
        if pause {
            a.started(upto, worker);
        }
    }

    /// Thread de supervision VAD : alimente EnergyVad depuis le RMS courant et
    /// déclenche l'auto-stop quand la parole s'arrête (silence >= hangover).
    /// Tourne tant qu'une session est active ; se termine sinon.
    fn spawn_vad_watcher(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::Builder::new()
            .name("vad-watcher".into())
            .spawn(move || loop {
                std::thread::sleep(TICK);
                let mut guard = me.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let Some(sess) = guard.as_mut() else {
                    return; // session terminée, watcher s'arrête
                };
                // Modèle batch : un aperçu toutes les 2 s quand on parle sans
                // pause, et l'avance à chaque pause. En streaming natif, le
                // worker possède le modèle et fait déjà les deux.
                let elapsed = sess.started_at.elapsed();
                if sess.stream.is_none() {
                    me.read_along(&sess.heard, &sess.ahead, sess.saw_speech, &mut sess.partial_at);
                }

                if me.ordered(sess) {
                    me.stop_alone(guard);
                    return;
                }

                // Introduction : le micro ne reste jamais ouvert, même dans le bruit.
                if me.rehearsing() && elapsed >= REHEARSAL {
                    me.stop_alone(guard);
                    return;
                }

                // Durée max d'enregistrement (tous modes) : arrêt + transcription,
                // comme un auto-stop VAD.
                let max_s = me.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).max_recording_s;
                if max_s > 0 && elapsed.as_secs() >= u64::from(max_s) {
                    log::info!("durée max d'enregistrement atteinte ({max_s} s) : arrêt");
                    drop(guard);
                    let _ = me.request_stop();
                    return;
                }

                // Auto-stop VAD (mode Auto uniquement, le mode est figé au start).
                let event = sess.vad.push_frame(sess.last_rms);
                if sess.last_rms >= sess.vad.threshold() {
                    sess.saw_speech = true;
                }
                if sess.saw_speech
                    && sess.vad_enabled
                    && event == crate::vad::VadEvent::SpeechEnded
                {
                    me.stop_alone(guard);
                    return;
                }
            })
            .ok();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RunFailure {
    /// Délai dépassé (le worker tourne peut-être encore).
    Timeout,
    /// Le worker a paniqué avant de rendre un résultat.
    Crashed,
}

fn run_with_timeout<T: Send + 'static>(
    timeout: Option<Duration>,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RunFailure> {
    use std::sync::mpsc::RecvTimeoutError;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match timeout {
        Some(t) => rx.recv_timeout(t).map_err(|e| match e {
            RecvTimeoutError::Timeout => RunFailure::Timeout,
            RecvTimeoutError::Disconnected => RunFailure::Crashed,
        }),
        None => rx.recv().map_err(|_| RunFailure::Crashed),
    }
}

/// Exécute une inférence annulable : publie le jeton du transcriber (remis à
/// zéro) pour que le timeout puisse l'interrompre, puis le retire.
fn cancellable<R>(
    inflight: &Mutex<Option<transcribe_cpp::CancelToken>>,
    t: &mut dyn Transcriber,
    run: impl FnOnce(&mut dyn Transcriber) -> R,
) -> R {
    let token = t.cancel_token();
    if let Some(tok) = &token {
        tok.reset();
        *inflight.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(tok.clone());
    }
    let r = run(t);
    if let Some(tok) = &token {
        *inflight.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        tok.reset(); // les appels suivants (partiels, stream) partent propres
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcriber::TranscribeError;
    use crate::transcriber::test_support::expect_recognized;

    struct FakeTranscriber;
    impl Transcriber for FakeTranscriber {
        fn transcribe(&mut self, samples: &[f32]) -> Result<String, TranscribeError> {
            Ok(format!("ECHO {} echantillons", samples.len()))
        }
    }

    struct FakeInserter {
        log: Arc<Mutex<Vec<String>>>,
    }
    impl Inserter for FakeInserter {
        fn insert(&self, text: &str, _: Duration) -> Result<(), String> {
            self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(text.to_string());
            Ok(())
        }
    }

    fn make_engine() -> (Arc<DictationEngine>, Arc<Mutex<Vec<EngineEvent>>>, Arc<Mutex<Vec<String>>>) {
        make_engine_with(Arc::new(|_| Ok(Box::new(FakeTranscriber))))
    }

    fn make_engine_with(
        factory: TranscriberFactory,
    ) -> (Arc<DictationEngine>, Arc<Mutex<Vec<EngineEvent>>>, Arc<Mutex<Vec<String>>>) {
        // Les tests ne doivent jamais émettre de son.
        crate::sounds::configure(false, 0);
        let fsm = StateMachine::new(SystemState::Idle);
        let events: Arc<Mutex<Vec<EngineEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let e2 = events.clone();
        let emitter: Emitter = Arc::new(move |ev| e2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(ev));
        let log = Arc::new(Mutex::new(Vec::new()));
        let inserter = Arc::new(FakeInserter { log: log.clone() });
        // Un fichier par moteur : les tests tournent en parallèle.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let tmp_db = std::env::temp_dir().join(format!("flashstt_test_history_{}_{n}.db", std::process::id()));
        let _ = std::fs::remove_file(&tmp_db);
        let history = Arc::new(crate::history::HistoryStore::open(&tmp_db).unwrap());
        // Dossier de modèles factice contenant le modèle par défaut : la dictée
        // n'est autorisée que si le modèle choisi est sur le disque.
        let model_dir = std::env::temp_dir().join(format!("flashstt3_test_models_{}", std::process::id()));
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join(Settings::default().model_name), b"x").unwrap();
        let engine = DictationEngine::new(
            Arc::new(fsm),
            Arc::new(RwLock::new(Settings::default())),
            model_dir,
            emitter,
            factory,
            inserter,
            Some(history),
        );
        (engine, events, log)
    }

    #[test]
    fn start_from_idle_attempts_capture() {
        let (engine, events, _) = make_engine();
        let res = engine.request_start();
        // Sans micro (CI) ou si la capture échoue : rollback Idle.
        // Le test accepte les deux issues selon l'environnement.
        if res.is_err() {
            let states: Vec<SystemState> = events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().filter_map(|e| match e {
                EngineEvent::State(s) => Some(*s),
                _ => None,
            }).collect();
            assert_eq!(states, vec![SystemState::Recording, SystemState::Idle]);
        } else {
            // capture OK (micro présent) : état Recording
            assert_eq!(engine.state(), SystemState::Recording);
            let _ = engine.request_stop();
        }
    }

    #[test]
    fn start_without_model_asks_for_download() {
        let (engine, events, _) = make_engine();
        engine.settings.write().unwrap().model_name = "absent-du-disque.bin".into();
        let before = events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len();
        assert!(engine.request_start().is_err());
        let evs = events.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(evs.len(), before + 1, "un seul événement : la demande de téléchargement");
        assert!(matches!(evs.last(), Some(EngineEvent::ModelMissing)));
        assert_eq!(engine.state(), SystemState::Idle, "aucun enregistrement démarré");
    }

    #[test]
    fn stop_without_recording_rejected() {
        let (engine, events, _) = make_engine();
        let before = events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len(); // new() émet l'état initial
        assert!(engine.request_stop().is_err());
        assert_eq!(events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len(), before);
    }

    #[test]
    fn transcribe_and_insert_full_flow() {
        let (engine, events, inserted) = make_engine();
        let samples = vec![0.1f32; 16000];
        let text = engine.transcribe_and_insert(&samples).unwrap();
        assert_eq!(text, "ECHO 16000 echantillons");
        assert_eq!(*inserted.lock().unwrap_or_else(std::sync::PoisonError::into_inner), vec!["ECHO 16000 echantillons".to_string()]);
        assert!(matches!(events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last(), Some(EngineEvent::Done(_))));
    }

    #[test]
    fn empty_audio_produces_error_event() {
        let (engine, events, inserted) = make_engine();
        let text = engine.transcribe_and_insert(&[]);
        assert!(text.is_err());
        assert!(inserted.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty());
        assert!(matches!(events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last(), Some(EngineEvent::Error(_))));
    }

    /// Rejoue `speech` à la cadence du micro, se tait `pause`, puis arrête.
    /// Renvoie le texte inséré et l'attente après l'arrêt.
    fn dictate(engine: &Arc<DictationEngine>, speech: &[f32], pause: Duration) -> (String, Duration) {
        let (heard, ahead) = (Mutex::new(Vec::new()), Arc::new(Mutex::new(Ahead::default())));
        let mut at = std::time::Instant::now();
        let limit = ahead::hush(Settings::default().vad_threshold);
        let mut audio = speech.to_vec();
        audio.resize(speech.len() + pause.as_millis() as usize * 16, 0.0);
        let begun = std::time::Instant::now();
        for (i, chunk) in audio.chunks(800).enumerate() {
            std::thread::sleep((TICK * (i as u32 + 1)).saturating_sub(begun.elapsed()));
            heard.lock().unwrap().extend_from_slice(chunk);
            engine.read_along(&heard, &ahead, true, &mut at);
        }
        let stop = std::time::Instant::now();
        engine.fsm.force_state(SystemState::Transcribing, "test");
        let text = engine.finish_ahead(&ahead, &audio, limit).unwrap();
        (text, stop.elapsed())
    }

    /// Vrai modèle : une pause avant l'arrêt suffit pour que le texte soit
    /// prêt, et il n'est pas moins bon qu'une lecture complète.
    #[test]
    fn text_is_ready_when_the_dictation_stops() {
        let Some(model) = std::env::var_os("FLASHSTT_TEST_MODEL").map(PathBuf::from) else { return };
        let path = model.clone();
        let (engine, _, log) = make_engine_with(Arc::new(move |_| {
            crate::transcriber::GgufTranscriber::new(&path, false, false, Some("fr".into()))
                .map(|t| Box::new(t) as Box<dyn Transcriber>)
                .map_err(|e| e.to_string())
        }));
        engine.ensure_loaded(&Settings::default()).map(drop).unwrap();
        let speech = crate::transcriber::test_support::load_wav_16k();
        let (text, waited) = dictate(&engine, &speech, Duration::from_millis(1500));
        assert!(crate::transcriber::test_support::expect_recognized(&text), "{text:?}");
        assert_eq!(log.lock().unwrap().as_slice(), [text]);
        assert!(waited < Duration::from_millis(100), "{waited:?} après l'arrêt");
        engine.shut_down();
    }

    #[test]
    fn no_order_slips_past_the_pilot() {
        let (engine, _, _) = make_engine();
        engine.settings.write().unwrap().voice_commands = true;
        engine.ask(true);
        assert!(engine.order("Appuie sur Entrée").is_some());
        engine.set_piloted(Arc::new(|| true));
        assert!(engine.order("Appuie sur Entrée").is_none());
    }

    #[test]
    fn finish_dictation_inserts_text_or_reports_silence() {
        let (engine, events, inserted) = make_engine();
        assert_eq!(engine.finish_dictation("bonjour".into(), &[]).unwrap(), "bonjour");
        assert_eq!(*inserted.lock().unwrap_or_else(std::sync::PoisonError::into_inner), vec!["bonjour".to_string()]);
        assert!(matches!(events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last(), Some(EngineEvent::Done(t)) if t == "bonjour"));
        assert_eq!(engine.state(), SystemState::Idle);
        assert_eq!(engine.finish_dictation(String::new(), &[]).unwrap(), "");
        assert_eq!(inserted.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len(), 1, "le silence n'insère rien");
        // Introduction : le texte est rendu à la fenêtre, jamais collé.
        engine.rehearse(true);
        engine.finish_dictation("essai".into(), &[]).unwrap();
        assert_eq!(inserted.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len(), 1);
        assert!(matches!(events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last(), Some(EngineEvent::Done(t)) if t == "essai"));
    }

    // ---- Streaming natif (Nemotron GGUF) : le chemin réel de l'app, sans
    // micro ni saisie clavier. Tant que le callback livrait du 48 kHz, ce
    // chemin ne recevait que de la parole ralentie ×3 et ne pouvait pas être
    // validé par les tests du moteur seul. ----

    /// Moteur branché sur le vrai GGUF Nemotron et le WAV de test. None si le
    /// modèle n'est pas sur le poste.
    fn make_nemotron_engine() -> Option<(Arc<DictationEngine>, Arc<Mutex<Vec<EngineEvent>>>, Vec<f32>)> {
        let path = crate::transcriber::test_support::nemotron_gguf()?;
        let factory: TranscriberFactory = Arc::new(move |_: &Settings| {
            let t = crate::transcriber::GgufTranscriber::new(&path, false, false, Some("fr".into()))
                .map_err(|e| e.to_string())?;
            Ok(Box::new(t) as Box<dyn Transcriber>)
        });
        let (engine, events, _) = make_engine_with(factory);
        engine.reload_model().expect("chargement du Nemotron");
        Some((engine, events, crate::transcriber::test_support::load_wav_16k()))
    }

    fn previews_of(events: &Arc<Mutex<Vec<EngineEvent>>>) -> Vec<String> {
        events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().filter_map(|e| match e {
            EngineEvent::Preview(t) => Some(t.clone()),
            _ => None,
        }).collect()
    }

    #[test]
    fn native_stream_dictation_at_mic_cadence() {
        let Some((engine, events, samples)) = make_nemotron_engine() else { return };
        let stream = engine.begin_native_stream().expect("le Nemotron doit streamer");
        // Chunks de 10 ms au rythme réel, comme le callback du micro.
        for chunk in samples.chunks(160) {
            stream.tx.send(chunk.to_vec()).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let text = engine.end_native_stream(stream, &samples);
        let previews = previews_of(&events);
        eprintln!(
            "dictée native: {text:?} | {} prévisualisations, dernière {:?}",
            previews.len(),
            previews.last()
        );
        assert!(!previews.is_empty(), "la prévisualisation doit partir pendant la dictée");
        assert!(previews.last().unwrap().len() >= 3);
        assert!(expect_recognized(&text), "texte final inattendu : {text:?}");
        assert!(engine.transcriber.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some(), "le transcriber doit être rendu au cache");
    }

    #[test]
    fn native_stream_falls_back_to_batch_when_stream_missed_audio() {
        let Some((engine, _, samples)) = make_nemotron_engine() else { return };
        let stream = engine.begin_native_stream().expect("le Nemotron doit streamer");
        // Seule la première moitié part au stream ; l'audio complet de la
        // dictée est pourtant disponible pour le repli.
        for chunk in samples[..samples.len() / 2].chunks(480) {
            stream.tx.send(chunk.to_vec()).unwrap();
        }
        std::thread::sleep(Duration::from_millis(400));
        let text = engine.end_native_stream(stream, &samples);
        eprintln!("repli batch: {text:?}");
        // « version » n'est prononcé que dans la seconde moitié du WAV.
        assert!(text.to_lowercase().contains("version"), "le repli doit couvrir toute la dictée : {text:?}");
    }

    #[test]
    fn native_stream_two_dictations_on_one_engine() {
        let Some((engine, _, samples)) = make_nemotron_engine() else { return };
        for round in 1..=2 {
            let stream = engine
                .begin_native_stream()
                .unwrap_or_else(|| panic!("dictée {round} : le transcriber doit être disponible"));
            for chunk in samples.chunks(480) {
                stream.tx.send(chunk.to_vec()).unwrap();
            }
            std::thread::sleep(Duration::from_millis(600));
            let text = engine.end_native_stream(stream, &samples);
            assert!(expect_recognized(&text), "dictée {round} : {text:?}");
        }
    }

    #[test]
    fn native_stream_restart_right_after_cancel() {
        let Some((engine, _, samples)) = make_nemotron_engine() else { return };
        let cancelled = engine.begin_native_stream().expect("le Nemotron doit streamer");
        // Équivalent d'Échap : on arrête le worker, son résultat est jeté.
        cancelled.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        // La dictée suivante démarre aussitôt : le transcriber doit revenir.
        let stream = engine
            .begin_native_stream()
            .expect("le transcriber doit être rendu après une annulation");
        for chunk in samples.chunks(480) {
            stream.tx.send(chunk.to_vec()).unwrap();
        }
        std::thread::sleep(Duration::from_millis(600));
        let text = engine.end_native_stream(stream, &samples);
        assert!(expect_recognized(&text), "dictée après annulation : {text:?}");
    }
}
