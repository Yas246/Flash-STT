//! Toutes les actions de l'app, sans rien savoir de l'interface : elle appelle
//! ces méthodes et reçoit des [`AppEvent`].
//!
//! Règle : aucune méthode longue sur le fil de l'interface. Celles qui
//! touchent au modèle, au réseau ou au disque partent dans un thread ici.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::engine::{DictationEngine, Emitter, EngineEvent, SystemInserter, TranscriberFactory};
use crate::history::{HistoryEntry, HistoryStore};
use crate::models::{HfFile, HfRepo, ModelInfo};
use crate::session::{SessionEntry, SessionEvent, SessionManager};
use crate::settings::Settings;
use crate::sounds::SoundKind;
use crate::state::{StateMachine, SystemState};
use crate::transcriber::{EngineKind, GgufTranscriber, NemotronTranscriber, Transcriber};

#[derive(Clone, Debug)]
pub enum AppEvent {
    Engine(EngineEvent),
    Session(SessionEvent),
    #[cfg(target_os = "macos")]
    Pilot(crate::pilot::PilotEvent),
    #[cfg(target_os = "macos")]
    TalkClosed,
    /// Niveau du test de micro (page Micro).
    Probe(f32),
    Progress { id: String, done: u64, total: u64 },
    Downloaded(String),
    DownloadStopped { id: String, why: Stopped },
    File { name: String, result: Result<String, String> },
    Repos(Result<Vec<HfRepo>, String>),
    Files { repo: String, result: Result<Vec<HfFile>, String> },
    Exported(Result<usize, String>),
    /// Réglages modifiés ailleurs que dans la page (modèle activé…).
    Settings(Box<Settings>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    Paused,
    Cancelled,
    Failed(String),
}

pub type AppEmitter = Arc<dyn Fn(AppEvent) + Send + Sync>;

#[derive(Clone, Debug)]
pub struct CatalogEntry {
    pub info: ModelInfo,
    pub installed: bool,
}

/// Le dossier des données sur Mac. Jamais un nom en `.app`.
pub const MAC_FOLDER: &str = "Flash STT";

/// Donne au dossier son nouveau nom, une seule fois. Si ça échoue, on garde
/// l'ancien : mieux vaut un doublon affiché que des données perdues de vue.
fn moved(old: PathBuf, new: PathBuf) -> PathBuf {
    if new.exists() || !old.is_dir() || std::fs::rename(&old, &new).is_ok() { new } else { old }
}

/// Dossiers de l'app.
#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// Modèles, réglages et historique des versions d'avant sont repris.
    ///
    /// Sur Mac, le dossier s'appelait `com.flashstt.app` : son nom finit en
    /// `.app`, donc macOS le prenait pour une application et montrait un
    /// deuxième Flash STT dans Spotlight et les lanceurs.
    pub fn system() -> Self {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("HOME").map(|h| {
                let sub = if cfg!(target_os = "macos") { "Library/Application Support" } else { ".local/share" };
                PathBuf::from(h).join(sub)
            })
        };
        let base = base.unwrap_or_else(|| PathBuf::from("data"));
        let old = base.join(crate::APP_ID);
        Self { root: if cfg!(target_os = "macos") { moved(old, base.join(MAC_FOLDER)) } else { old } }
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }
    pub fn log(&self) -> PathBuf {
        self.root.join("logs").join("flashstt.log")
    }
    pub fn sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }
    pub fn collect(&self) -> PathBuf {
        self.root.join("collecte")
    }
}

fn log_level(level: &str) -> log::LevelFilter {
    match level {
        "off" => log::LevelFilter::Off,
        "error" => log::LevelFilter::Error,
        "warn" => log::LevelFilter::Warn,
        "debug" => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    }
}

/// Ce que fait le raccourci de dictée pendant l'introduction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lesson {
    None,
    /// L'appui est montré, rien n'est enregistré.
    Press,
    /// Vraie dictée, mais le texte reste dans la page.
    Rehearse,
}

pub struct Controller {
    pressing: AtomicBool,
    pub engine: Arc<DictationEngine>,
    pub paths: Paths,
    settings: Arc<RwLock<Settings>>,
    session: SessionManager,
    history: Arc<HistoryStore>,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    downloading: Arc<AtomicBool>,
    probe: Mutex<Option<crate::audio::AudioCapture>>,
    #[cfg(target_os = "macos")]
    pub pilot: Arc<crate::pilot::Pilot>,
    #[cfg(target_os = "macos")]
    pub talk: crate::pilot::talk::Talk,
    emit: AppEmitter,
}

impl Controller {
    pub fn new(paths: Paths, emit: AppEmitter) -> Result<Arc<Self>, String> {
        std::fs::create_dir_all(paths.models()).map_err(|e| format!("{} : {e}", paths.root.display()))?;
        let loaded = Settings::load(&paths.settings());
        crate::logging::init(&paths.log(), log_level(&loaded.log_level));
        crate::sounds::configure(loaded.sounds_enabled, loaded.sound_volume);
        crate::diarize::remove_legacy(&paths.models());
        let settings = Arc::new(RwLock::new(loaded));

        let engine_emit: Emitter = {
            let emit = Arc::clone(&emit);
            Arc::new(move |e| emit(AppEvent::Engine(e)))
        };
        let history = Arc::new(HistoryStore::open(&paths.root.join("flashstt.db"))?);
        let engine = DictationEngine::new(
            Arc::new(StateMachine::new(SystemState::Idle)),
            Arc::clone(&settings),
            paths.models(),
            engine_emit,
            transcriber_factory(paths.models()),
            Arc::new(SystemInserter::new(Arc::clone(&settings))),
            Some(Arc::clone(&history)),
        );
        engine.set_collect_dir(paths.collect());
        let session_emit: crate::session::SessionEmitter = {
            let emit = Arc::clone(&emit);
            Arc::new(move |e| emit(AppEvent::Session(e)))
        };
        let session = SessionManager::new(Arc::clone(&engine), session_emit, paths.sessions());
        #[cfg(target_os = "macos")]
        let pilot = {
            let emit = Arc::clone(&emit);
            crate::pilot::Pilot::new(paths.root.clone(), Arc::new(move |e| emit(AppEvent::Pilot(e))))
        };
        Ok(Arc::new(Self {
            #[cfg(target_os = "macos")]
            pilot,
            #[cfg(target_os = "macos")]
            talk: crate::pilot::talk::Talk::default(),
            pressing: AtomicBool::new(false),
            engine,
            paths,
            settings,
            session,
            history,
            cancel: Arc::default(),
            pause: Arc::default(),
            downloading: Arc::default(),
            probe: Mutex::new(None),
            emit,
        }))
    }

    /// Charge le modèle dès le lancement, pas à la première dictée.
    pub fn warm_start(self: &Arc<Self>) {
        self.engine.learn_apps();
        #[cfg(target_os = "macos")]
        self.pilot.let_agents_in(self.settings().pilot_door);
        if self.model_ready() {
            self.reload_model();
        }
    }

    fn reload_model(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            if let Err(e) = me.engine.reload_model() {
                log::warn!("chargement du modèle : {e}");
                (me.emit)(AppEvent::Engine(EngineEvent::Error(format!("Modèle illisible : {e}"))));
            }
        });
    }

    // ---- Réglages ----

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Enregistre les réglages et applique ce qui en dépend (sons, journal,
    /// modèle). Les raccourcis et l'overlay sont du ressort de l'hôte.
    pub fn save_settings(self: &Arc<Self>, new: &Settings) -> Result<(), String> {
        let old = std::mem::replace(
            &mut *self.settings.write().unwrap_or_else(PoisonError::into_inner),
            new.clone(),
        );
        Settings::save(&self.paths.settings(), new).map_err(|e| format!("Réglages non enregistrés : {e}"))?;
        crate::sounds::configure(new.sounds_enabled, new.sound_volume);
        if old.log_level != new.log_level {
            crate::logging::set_level(log_level(&new.log_level));
        }
        #[cfg(target_os = "macos")]
        self.pilot.let_agents_in(new.pilot_door);
        // Langue et accélération font partie du modèle chargé.
        let stale = old.language != new.language || old.engine_backend != new.engine_backend;
        if stale && self.model_ready() {
            self.reload_model();
        }
        Ok(())
    }

    // ---- Introduction ----

    pub fn set_lesson(&self, l: Lesson) {
        self.pressing.store(l == Lesson::Press, Ordering::Release);
        self.engine.rehearse(l == Lesson::Rehearse);
    }

    /// Le raccourci sert à apprendre, pas à dicter.
    pub fn pressing(&self) -> bool {
        self.pressing.load(Ordering::Acquire)
    }

    // ---- Dictée ----

    pub fn model_ready(&self) -> bool {
        self.engine.model_installed(&self.settings().model_name)
    }

    pub fn start(self: &Arc<Self>) {
        self.engine.ask(false);
        let engine = Arc::clone(&self.engine);
        std::thread::spawn(move || engine.request_start());
    }

    // ---- Conversation ----

    /// Ouvre la conversation : on écoute jusqu'à ce qu'elle soit finie.
    #[cfg(target_os = "macos")]
    pub fn talk_open(self: &Arc<Self>) {
        self.pilot.forget();
        let turn = self.talk.open();
        crate::sounds::play(SoundKind::Start);
        self.talk_listen();
        // Un micro oublié se ferme tout seul.
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            while me.talk.is(turn) {
                std::thread::sleep(std::time::Duration::from_secs(1));
                if me.pilot.running() {
                    me.talk.touch();
                } else if me.talk.is(turn) && me.talk.quiet() {
                    log::info!("conversation finie : plus rien entendu");
                    me.talk_close();
                }
            }
        });
    }

    /// Rouvre le micro pour la phrase suivante, si la conversation dure encore.
    #[cfg(target_os = "macos")]
    pub fn talk_listen(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            if !me.talk.on() || me.engine.state() != SystemState::Idle {
                return;
            }
            me.engine.ask(true);
            if me.engine.request_start().is_err() {
                me.talk_close();
            } else if !me.talk.on() {
                // Fermée pendant que le micro s'ouvrait.
                let _ = me.engine.request_cancel();
            }
        });
    }

    /// Ferme la conversation. Ce qui est en train de se faire s'arrête aussi.
    #[cfg(target_os = "macos")]
    pub fn talk_close(self: &Arc<Self>) {
        if !self.talk.close() {
            return;
        }
        if self.pilot.running() {
            self.pilot.stop();
        }
        crate::sounds::play(SoundKind::Stop);
        if self.engine.state() == SystemState::Recording {
            self.cancel_recording();
        }
        (self.emit)(AppEvent::TalkClosed);
    }

    /// Une question vient d'être posée : on oublie ce qui se disait, et on
    /// rouvre le micro pour la réponse.
    #[cfg(target_os = "macos")]
    pub fn talk_ask(self: &Arc<Self>) {
        if self.talk.on() && self.engine.state() == SystemState::Recording {
            self.cancel_recording();
        }
    }

    /// Une phrase vient d'être dite.
    #[cfg(target_os = "macos")]
    pub fn talk_heard(self: &Arc<Self>, text: &str) -> crate::pilot::talk::Said {
        use crate::pilot::talk::{Said, hear};
        if !self.talk.on() {
            return Said::End;
        }
        let began = self.engine.phrase_began();
        let said = hear(text, self.pilot.hands.asked_at().map(|t| began > t), self.pilot.running());
        if said != Said::Nothing {
            self.talk.touch();
        }
        match said.clone() {
            Said::Yes => self.pilot.hands.answer(true),
            Said::No => self.pilot.hands.answer(false),
            Said::Stop => {
                self.talk.clear();
                self.pilot.stop();
            }
            Said::End => self.talk_close(),
            Said::Instead(request) => {
                self.talk.clear();
                self.talk.later(request);
                self.pilot.hands.answer(false);
            }
            Said::Ask(request) => {
                self.talk.later(request);
                self.talk_next();
            }
            Said::Then(request) => self.talk.later(request),
            Said::Nothing => {}
        }
        said
    }

    /// Passe à la demande suivante, si rien ne se fait.
    #[cfg(target_os = "macos")]
    pub fn talk_next(self: &Arc<Self>) {
        if self.pilot.running() {
            return;
        }
        if let Some(request) = self.talk.next() {
            self.pilot(request);
        }
    }

    #[cfg(target_os = "macos")]
    pub fn pilot(self: &Arc<Self>, request: String) {
        let brain = match self.settings().pilot_brain.as_str() {
            "claude" => crate::pilot::Brain::Claude,
            "codex" => crate::pilot::Brain::Codex,
            "opencode" => crate::pilot::Brain::OpenCode,
            _ => crate::pilot::Brain::Local,
        };
        self.pilot.start(request, brain);
    }

    pub fn stop(self: &Arc<Self>) {
        let engine = Arc::clone(&self.engine);
        std::thread::spawn(move || engine.request_stop());
    }

    pub fn cancel_recording(self: &Arc<Self>) {
        let engine = Arc::clone(&self.engine);
        std::thread::spawn(move || engine.request_cancel());
    }

    pub fn toggle_recording(self: &Arc<Self>) {
        if self.engine.state() == SystemState::Recording { self.stop() } else { self.start() }
    }

    /// Suspend (modèle déchargé, dictée refusée) ou réactive.
    pub fn toggle_pause(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            match me.engine.state() {
                SystemState::Paused => {
                    crate::sounds::play(SoundKind::Resume);
                    me.engine.mark_resumed();
                    // Prêt avant la prochaine dictée.
                    if me.model_ready() {
                        let _ = me.engine.reload_model();
                    }
                }
                SystemState::Idle => {
                    crate::sounds::play(SoundKind::Pause);
                    me.engine.mark_paused();
                    me.engine.unload_model();
                }
                // Une dictée ou une session en cours n'est jamais coupée.
                _ => crate::sounds::play(SoundKind::Reject),
            }
        });
    }

    /// Transcrit un fichier audio (jamais inséré ni ajouté à l'historique).
    pub fn transcribe_file(self: &Arc<Self>, path: PathBuf) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let result = crate::audio::decode_file_to_16k(&path).and_then(|samples| {
                if samples.is_empty() {
                    return Err("Ce fichier ne contient pas de son lisible.".into());
                }
                me.engine.transcribe_samples(&samples)
            });
            (me.emit)(AppEvent::File { name, result });
        });
    }

    // ---- Modèles ----

    pub fn catalog(&self) -> Vec<CatalogEntry> {
        let dir = self.paths.models();
        crate::models::catalog()
            .into_iter()
            .map(|info| CatalogEntry { installed: crate::models::is_installed(&dir, &info.id), info })
            .collect()
    }

    pub fn diarize_installed(&self) -> bool {
        crate::models::is_installed(&self.paths.models(), crate::diarize::FILE)
    }

    pub fn set_model(self: &Arc<Self>, id: &str) -> Result<(), String> {
        if !crate::models::writes_voice(id) {
            return Err("Ce modèle ne met pas la voix en texte.".into());
        }
        if !crate::models::is_installed(&self.paths.models(), id) {
            return Err(format!("Modèle non téléchargé : {id}"));
        }
        let mut s = self.settings();
        s.model_name = id.to_string();
        self.save_settings(&s)?;
        (self.emit)(AppEvent::Settings(Box::new(s)));
        self.reload_model();
        Ok(())
    }

    /// Un seul téléchargement à la fois (les drapeaux pause et annulation
    /// sont partagés).
    pub fn download(self: &Arc<Self>, repo: String, id: String) -> Result<(), String> {
        if self.downloading.swap(true, Ordering::AcqRel) {
            return Err("Un téléchargement est déjà en cours.".into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.pause.store(false, Ordering::Relaxed);
        let model = ModelInfo {
            name: id.clone(),
            description: String::new(),
            size_mb: 0,
            kind: match Path::new(&id).extension().and_then(|e| e.to_str()) {
                Some("gguf") => "gguf",
                Some("bin") => "whisper",
                _ => "streaming",
            },
            id: id.clone(),
            repo,
        };
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let emit = Arc::clone(&me.emit);
            let progress_id = id.clone();
            // 64 Ko par tour : on ne prévient l'interface que 10 fois par seconde.
            let last = Mutex::new(None::<std::time::Instant>);
            let on_progress = move |done, total| {
                let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
                if done >= total || last.is_none_or(|t| t.elapsed().as_millis() >= 100) {
                    *last = Some(std::time::Instant::now());
                    emit(AppEvent::Progress { id: progress_id.clone(), done, total });
                }
            };
            let (dir, cancel, pause) = (me.paths.models(), Arc::clone(&me.cancel), Arc::clone(&me.pause));
            let result = if model.kind == "streaming" {
                crate::models::download_dir(&dir, &model, on_progress, cancel, pause)
            } else {
                crate::models::download(&dir, &model, on_progress, cancel, pause)
            };
            me.downloading.store(false, Ordering::Release);
            match result {
                Ok(_) => {
                    me.activate_if_first(&id);
                    (me.emit)(AppEvent::Downloaded(id));
                }
                Err(e) => {
                    let why = match e.0.as_str() {
                        "paused" => Stopped::Paused,
                        "annulé" | "annule" => Stopped::Cancelled,
                        other => Stopped::Failed(other.to_string()),
                    };
                    (me.emit)(AppEvent::DownloadStopped { id, why });
                }
            }
        });
        Ok(())
    }

    /// Premier modèle téléchargé alors que le modèle choisi est absent : il
    /// devient le modèle actif, sinon les dictées resteraient refusées.
    fn activate_if_first(self: &Arc<Self>, id: &str) {
        if !crate::models::writes_voice(id) || self.model_ready() {
            return;
        }
        log::info!("{id} devient le modèle actif");
        if let Err(e) = self.set_model(id) {
            log::warn!("activation de {id} impossible : {e}");
        }
    }

    pub fn pause_download(&self) {
        self.pause.store(true, Ordering::Relaxed);
    }

    /// Annule le téléchargement en cours, ou jette celui qui était en pause.
    pub fn cancel_download(&self, id: &str) {
        self.cancel.store(true, Ordering::Relaxed);
        if !self.downloading.load(Ordering::Acquire) {
            let _ = std::fs::remove_file(self.paths.models().join(format!("{id}.part")));
        }
    }

    pub fn search_repos(self: &Arc<Self>, query: String) {
        let emit = Arc::clone(&self.emit);
        std::thread::spawn(move || emit(AppEvent::Repos(crate::models::search_repos(&query))));
    }

    pub fn repo_files(self: &Arc<Self>, repo: String) {
        let emit = Arc::clone(&self.emit);
        std::thread::spawn(move || {
            let result = crate::models::repo_files(&repo);
            emit(AppEvent::Files { repo, result });
        });
    }

    /// Montre une erreur venue d'un thread de l'interface.
    pub fn report(&self, e: String) {
        (self.emit)(AppEvent::Engine(EngineEvent::Error(e)));
    }

    // ---- Micro et sons ----

    pub fn microphones() -> Vec<String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host()
            .input_devices()
            .map(|all| all.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default()
    }

    pub fn start_probe(self: &Arc<Self>) -> Result<(), String> {
        let mut probe = self.probe.lock().unwrap_or_else(PoisonError::into_inner);
        if probe.is_none() {
            let emit = Arc::clone(&self.emit);
            let device = self.settings().audio_device;
            *probe = Some(crate::audio::AudioCapture::start(
                move |rms, _| emit(AppEvent::Probe(rms)),
                Some(device),
            )?);
        }
        Ok(())
    }

    pub fn stop_probe(&self) {
        if let Some(capture) = self.probe.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = capture.stop();
        }
    }

    // ---- Historique ----

    pub fn history(&self, query: &str, limit: u32) -> Result<Vec<HistoryEntry>, String> {
        self.history.list(query, limit)
    }

    pub fn history_delete(&self, id: i64) -> Result<(), String> {
        self.history.delete(id)
    }

    pub fn history_clear(&self) -> Result<(), String> {
        self.history.clear()
    }

    // ---- Sessions ----

    pub fn session_toggle(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            if let Err(e) = me.session_toggle_now() {
                (me.emit)(AppEvent::Session(SessionEvent::Error(e)));
            }
        });
    }

    fn session_toggle_now(&self) -> Result<(), String> {
        if self.engine.is_paused() {
            crate::sounds::play(SoundKind::Reject);
            return Err("Flash STT est en pause.".into());
        }
        let s = self.settings();
        if !self.session.is_running() && !self.engine.model_installed(&s.model_name) {
            crate::sounds::play(SoundKind::Reject);
            (self.emit)(AppEvent::Engine(EngineEvent::ModelMissing));
            return Ok(());
        }
        let diarize = (s.session_diarize && self.diarize_installed()).then(|| crate::session::DiarizeConfig {
            model: crate::models::resolve_model(&self.paths.models(), crate::diarize::FILE),
            backend: s.engine_backend.clone(),
        });
        self.session.toggle(crate::session_audio::SessionSource::parse(&s.session_source), s.audio_device, diarize)
    }

    pub fn sessions(&self) -> Result<Vec<SessionEntry>, String> {
        crate::session::list(&self.paths.sessions()).map_err(|e| e.to_string())
    }

    /// Chemin d'une session à partir de son nom de fichier, et de rien d'autre.
    pub fn session_path(&self, name: &str) -> Result<PathBuf, String> {
        if !crate::session::is_session_file_name(name) {
            return Err(format!("Nom de session invalide : {name}"));
        }
        let path = self.paths.sessions().join(name);
        if path.is_file() { Ok(path) } else { Err("Cette session n'existe plus.".into()) }
    }

    pub fn read_session(&self, name: &str) -> Result<String, String> {
        std::fs::read_to_string(self.session_path(name)?).map_err(|e| e.to_string())
    }

    // ---- Collecte ----

    pub fn collect_stats(&self) -> crate::collect::Stats {
        crate::collect::stats(&self.paths.collect())
    }

    pub fn collect_export(self: &Arc<Self>, dest: PathBuf) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            (me.emit)(AppEvent::Exported(crate::collect::export_zip(&me.paths.collect(), &dest)));
        });
    }

    pub fn collect_clear(&self) -> Result<(), String> {
        crate::collect::clear(&self.paths.collect()).map_err(|e| e.to_string())
    }

    pub fn log_tail(&self, lines: usize) -> Vec<String> {
        crate::logging::tail(&self.paths.log(), lines)
    }
}

fn transcriber_factory(models: PathBuf) -> TranscriberFactory {
    Arc::new(move |s: &Settings| {
        let path = crate::models::resolve_model(&models, &s.model_name);
        // « auto » n'est pas un code de langue : None = détection par le modèle.
        let language = (s.language != "auto" && !s.language.is_empty()).then(|| s.language.clone());
        let (cpu, cuda) = (s.engine_backend == "cpu", s.engine_backend == "cuda");
        let built: Result<Box<dyn Transcriber>, _> = match crate::transcriber::detect_kind(&path) {
            EngineKind::Nemotron => NemotronTranscriber::new(&path).map(|t| Box::new(t) as _),
            _ => GgufTranscriber::new_bin(&path, cpu, cuda, language).map(|t| Box::new(t) as _),
        };
        built.map_err(|e| e.to_string())
    })
}

#[test]
fn the_old_data_folder_is_renamed_with_everything_in_it() {
    let base = std::env::temp_dir().join(format!("flash-dossier-{}", std::process::id()));
    let (old, new) = (base.join(crate::APP_ID), base.join(MAC_FOLDER));
    std::fs::create_dir_all(old.join("models")).unwrap();
    std::fs::write(old.join("models/a.bin"), b"voix").unwrap();
    assert_eq!(moved(old.clone(), new.clone()), new);
    assert_eq!(std::fs::read(new.join("models/a.bin")).unwrap(), b"voix");
    assert!(!old.exists());
    // Déjà renommé : rien ne bouge.
    assert_eq!(moved(old, new.clone()), new);
    std::fs::remove_dir_all(&base).unwrap();
}
