//! L'interface : un état (`Ui`), une vue par page, aucune logique métier
//! (elle est dans `Controller`).

pub mod dates;
pub mod guide;
mod history;
mod home;
mod icons;
pub mod kit;
mod looks;
mod models;
pub mod overlay;
pub mod pointer;
pub mod samples;
mod sessions;
mod settings;
pub mod shell;
pub mod stage;
pub mod theme;
mod welcome;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::controller::{AppEvent, CatalogEntry, Controller, Stopped};
use crate::engine::EngineEvent;
use crate::history::HistoryEntry;
use crate::models::{HfFile, HfRepo};
use crate::session::{SessionEntry, SessionEvent};
use crate::settings::Settings;
use crate::state::SystemState;
use stage::Wave;

pub const MACHINE: &str = if cfg!(target_os = "macos") { "ce Mac" } else { "ce PC" };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    History,
    Sessions,
    Models,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Dictate,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Pilot,
    Text,
    Audio,
    Look,
    System,
    Help,
}

/// Le raccourci qui dicte un texte.
pub const DICTATES: Hotkey = if cfg!(target_os = "macos") { Hotkey::Dictate } else { Hotkey::Record };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hotkey {
    Record,
    Pause,
    Session,
    Dictate,
}

/// Question posée avant une action irréversible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirm {
    ClearHistory,
    ClearCollect,
    Reset,
}

#[derive(Clone, Debug, Default)]
pub struct Download {
    pub done: u64,
    pub total: u64,
    pub paused: bool,
    /// Dépôt d'origine, pour reprendre.
    pub repo: String,
}

#[derive(Clone, Debug, Default)]
pub struct SessionView {
    pub running: bool,
    /// Arrêt demandé : les dernières secondes s'écrivent encore.
    pub stopping: bool,
    pub diarizing: bool,
    pub started: Option<Instant>,
    pub text: String,
    pub error: Option<String>,
    pub saved: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum FileJob {
    Idle,
    Running(String),
    Done { name: String, text: String },
    Failed { name: String, why: String },
}

pub struct Toast {
    pub text: String,
    pub bad: bool,
    pub until: Instant,
}

/// Ce que seul l'hôte sait faire (raccourcis globaux, overlay, fenêtre).
pub trait Host: Send + Sync {
    /// Applique les réglages côté système. Une erreur annule le changement.
    fn apply(&self, old: &Settings, new: &Settings) -> Result<(), String>;
    /// Coupe les raccourcis pendant qu'on en choisit un nouveau.
    fn pause_hotkeys(&self, paused: bool);
    /// Rend le focus à l'app précédente.
    fn step_aside(&self);
    fn autostart(&self) -> bool;
    fn set_autostart(&self, on: bool) -> Result<(), String>;
    /// Ouvre la liste Accessibilité, avec l'app à y glisser juste en dessous.
    fn guide(&self);
    fn end_guide(&self);
}

pub struct Ui {
    /// `None` dans les captures et les tests : la vue ne dépend que de l'état.
    pub ctl: Option<Arc<Controller>>,
    pub host: Option<Arc<dyn Host>>,
    pub s: Settings,
    /// L'introduction, tant qu'elle n'est pas finie.
    pub welcome: Option<welcome::Welcome>,
    pub page: Page,
    pub tab: Tab,
    pub state: SystemState,
    pub preview: String,
    /// Une conversation est ouverte (Mac).
    pub talking: bool,
    pub last: String,
    pub wave: Wave,
    pub probe: Wave,
    pub probing: bool,
    pub devices: Vec<String>,
    pub catalog: Vec<CatalogEntry>,
    pub diarize_ready: bool,
    pub downloads: BTreeMap<String, Download>,
    /// La recherche Hugging Face est-elle dépliée ?
    pub hf_shown: bool,
    pub hf_query: TextEdit,
    pub hf_asked: String,
    pub hf_loading: bool,
    pub hf: Option<Result<Vec<HfRepo>, String>>,
    pub hf_open: Option<String>,
    pub hf_files: HashMap<String, Result<Vec<HfFile>, String>>,
    pub history: Vec<HistoryEntry>,
    pub query: TextEdit,
    pub expanded: Option<i64>,
    /// Dictée dont on demande s'il faut vraiment la supprimer.
    pub deleting: Option<i64>,
    pub session: SessionView,
    pub sessions: Vec<SessionEntry>,
    pub session_open: Option<(String, String)>,
    pub file: FileJob,
    pub dropping: bool,
    pub capture: Option<Hotkey>,
    pub select: Option<&'static str>,
    pub confirm: Option<Confirm>,
    pub toast: Option<Toast>,
    pub autostart: bool,
    pub can_type: bool,
    /// L'app à glisser dans la liste Accessibilité (Mac, app installée).
    pub to_drag: Option<std::path::PathBuf>,
    pub collect: crate::collect::Stats,
    pub exporting: bool,
    pub logs: Vec<String>,
    pub today: crate::platform::Local,
}

impl Ui {
    pub fn new(s: Settings) -> Self {
        Self {
            ctl: None,
            host: None,
            s,
            welcome: None,
            page: Page::Home,
            tab: Tab::Dictate,
            state: SystemState::Idle,
            preview: String::new(),
            talking: false,
            last: String::new(),
            wave: Wave::default(),
            probe: Wave::default(),
            probing: false,
            devices: Vec::new(),
            catalog: crate::models::catalog().into_iter().map(|info| CatalogEntry { info, installed: false }).collect(),
            diarize_ready: false,
            downloads: BTreeMap::new(),
            hf_shown: false,
            hf_query: TextEdit::new(""),
            hf_asked: String::new(),
            hf_loading: false,
            hf: None,
            hf_open: None,
            hf_files: HashMap::new(),
            history: Vec::new(),
            query: TextEdit::new(""),
            expanded: None,
            deleting: None,
            session: SessionView::default(),
            sessions: Vec::new(),
            session_open: None,
            file: FileJob::Idle,
            dropping: false,
            capture: None,
            select: None,
            confirm: None,
            toast: None,
            autostart: false,
            can_type: true,
            to_drag: None,
            collect: crate::collect::Stats { count: 0, seconds: 0.0, bytes: 0 },
            exporting: false,
            logs: Vec::new(),
            today: crate::platform::local_now(),
        }
    }

    pub fn attach(&mut self, ctl: Arc<Controller>, host: Arc<dyn Host>) {
        self.s = ctl.settings();
        self.autostart = host.autostart();
        self.ctl = Some(Arc::clone(&ctl));
        self.host = Some(host);
        self.to_drag = crate::platform::app_to_drag();
        self.refresh_models();
        self.refresh_history();
        self.greet(&ctl);
    }

    /// Demande au système le droit d'écrire dans les autres apps, par le geste
    /// le plus court qu'il accepte.
    pub fn allow_typing(&mut self) {
        match &self.host {
            Some(h) if self.to_drag.is_some() => h.guide(),
            _ => crate::platform::ask_to_type(),
        }
    }

    // ---- Données ----

    pub fn dark(&self, system: bool) -> bool {
        theme::is_dark(&self.s.theme, system)
    }

    pub fn model_ready(&self) -> bool {
        self.ctl.as_ref().map_or_else(
            || self.catalog.iter().any(|m| m.installed && m.info.id == self.s.model_name),
            |c| c.model_ready(),
        )
    }

    pub fn model_name(&self, id: &str) -> String {
        self.catalog.iter().find(|m| m.info.id == id).map_or_else(
            || id.trim_start_matches("ggml-").trim_end_matches(".bin").trim_end_matches(".gguf").to_string(),
            |m| m.info.name.clone(),
        )
    }

    pub fn refresh_models(&mut self) {
        if let Some(c) = &self.ctl {
            self.catalog = c.catalog();
            let mine = models::found(&c.paths.models(), &self.catalog);
            self.catalog.extend(mine);
            self.diarize_ready = c.diarize_installed();
        }
    }

    pub fn refresh_history(&mut self) {
        let Some(c) = &self.ctl else { return };
        let q = self.query.text.trim().to_string();
        // En recherche on parcourt tout l'historique, pas seulement la tête.
        match c.history(&q, if q.is_empty() { 300 } else { 20_000 }) {
            Ok(mut rows) => {
                rows.truncate(300);
                self.history = rows;
            }
            Err(e) => self.say_bad(e),
        }
    }

    pub fn refresh_sessions(&mut self) {
        let Some(c) = &self.ctl else { return };
        match c.sessions() {
            Ok(list) => self.sessions = list,
            Err(e) => self.session.error = Some(e),
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), bad: false, until: Instant::now() + Duration::from_millis(2200) });
    }

    pub fn say_bad(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), bad: true, until: Instant::now() + Duration::from_secs(7) });
    }

    pub fn try_or_say<T>(&mut self, r: Result<T, String>) -> Option<T> {
        r.map_err(|e| self.say_bad(e)).ok()
    }

    /// Change un réglage, l'enregistre et l'applique. Refusé par le système
    /// (raccourci déjà pris…) : l'ancien réglage est gardé.
    pub fn save(&mut self, change: impl FnOnce(&mut Settings)) -> bool {
        let old = self.s.clone();
        change(&mut self.s);
        let new = self.s.clone();
        if let Some(h) = self.host.clone() {
            if let Err(e) = h.apply(&old, &new) {
                self.s = old;
                self.say_bad(e);
                return false;
            }
        }
        if let Some(c) = self.ctl.clone() {
            let saved = c.save_settings(&new);
            self.try_or_say(saved);
        }
        true
    }

    // ---- Navigation ----

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.select = None;
        self.leave_mic_test();
        self.end_capture();
        match page {
            Page::Home | Page::History => self.refresh_history(),
            Page::Sessions => {
                self.refresh_sessions();
                self.refresh_models();
            }
            Page::Models => self.refresh_models(),
            Page::Settings => self.open_tab(self.tab),
        }
    }

    pub fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.select = None;
        self.leave_mic_test();
        self.end_capture();
        match tab {
            Tab::Audio if self.ctl.is_some() => self.devices = Controller::microphones(),
            Tab::Help => {
                if let Some(c) = &self.ctl {
                    self.collect = c.collect_stats();
                    self.logs = c.log_tail(200);
                }
            }
            _ => {}
        }
    }

    pub fn leave_mic_test(&mut self) {
        if std::mem::take(&mut self.probing) {
            if let Some(c) = &self.ctl {
                c.stop_probe();
            }
            self.probe.rest();
        }
    }

    pub fn toggle_mic_test(&mut self) {
        if self.probing {
            self.leave_mic_test();
        } else if let Some(c) = self.ctl.clone() {
            let started = c.start_probe();
            self.probing = self.try_or_say(started).is_some();
        }
    }

    // ---- Raccourcis ----

    pub fn begin_capture(&mut self, which: Hotkey) {
        if self.capture.is_none() {
            if let Some(h) = &self.host {
                h.pause_hotkeys(true);
            }
        }
        self.capture = Some(which);
    }

    pub fn end_capture(&mut self) {
        if self.capture.take().is_some() {
            if let Some(h) = &self.host {
                h.pause_hotkeys(false);
            }
        }
    }

    /// Touche pressée pendant le choix d'un raccourci.
    pub fn capture_key(&mut self, ev: &KeyEvent) {
        let Some(which) = self.capture else { return };
        if ev.key == Key::Escape && !(ev.mods.ctrl || ev.mods.alt || ev.mods.logo) {
            self.end_capture();
            return;
        }
        let Some(combo) = combo(ev) else { return };
        if !combo.contains('+') && !combo.starts_with('f') || combo.starts_with("shift+") && combo.matches('+').count() == 1 && !combo.contains("+f") {
            let with = if cfg!(target_os = "macos") { "Cmd, Ctrl, Option" } else { "Ctrl, Alt" };
            self.say_bad(format!("Ajoute {with} ou une touche F1 à F24, sinon cette touche ne s'écrirait plus nulle part."));
            return;
        }
        let taken = [(Hotkey::Record, &self.s.hotkey), (Hotkey::Pause, &self.s.hotkey_pause), (Hotkey::Session, &self.s.hotkey_session), (Hotkey::Dictate, &self.s.hotkey_dictate)]
            .iter()
            .any(|(k, v)| *k != which && **v == combo);
        if taken {
            self.say_bad("Ce raccourci sert déjà à autre chose dans Flash STT.");
            return;
        }
        self.capture = None;
        // `save` réinscrit les raccourcis, avec le nouveau.
        let saved = self.save(|s| match which {
            Hotkey::Record => s.hotkey = combo,
            Hotkey::Pause => s.hotkey_pause = combo,
            Hotkey::Session => s.hotkey_session = combo,
            Hotkey::Dictate => s.hotkey_dictate = combo,
        });
        if saved {
            self.say("Raccourci enregistré");
        }
        if let Some(h) = &self.host {
            h.pause_hotkeys(false);
        }
    }

    // ---- Modèles ----

    pub fn download(&mut self, repo: String, id: String) {
        let Some(c) = self.ctl.clone() else { return };
        let started = c.download(repo.clone(), id.clone());
        if self.try_or_say(started).is_some() {
            let d = self.downloads.entry(id).or_default();
            d.paused = false;
            d.repo = repo;
            // Choisi dans la liste, sans passer par le bouton de l'introduction.
            if let Some(w) = &mut self.welcome {
                w.begun = true;
            }
        }
    }

    pub fn cancel_download(&mut self, id: &str) {
        if let Some(c) = &self.ctl {
            c.cancel_download(id);
        }
        self.downloads.remove(id);
    }

    pub fn search_models(&mut self) {
        let q = self.hf_query.text.trim().to_string();
        if let Some(c) = &self.ctl {
            if self.hf.is_none() || q != self.hf_asked {
                self.hf_loading = true;
                self.hf_asked = q.clone();
                c.search_repos(q);
            }
        }
    }

    // ---- Fichier audio ----

    pub fn transcribe(&mut self, path: PathBuf) {
        let Some(c) = self.ctl.clone() else { return };
        if matches!(self.file, FileJob::Running(_)) {
            self.say_bad("Un fichier est déjà en cours de transcription.");
            return;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.file = FileJob::Running(name);
        c.transcribe_file(path);
    }

    // ---- Événements du moteur ----

    pub fn on_event(&mut self, e: AppEvent) {
        match e {
            AppEvent::Engine(e) => self.on_engine(e),
            AppEvent::Session(e) => self.on_session(e),
            AppEvent::Probe(_) => {}
            #[cfg(target_os = "macos")]
            AppEvent::Pilot(_) => {}
            #[cfg(target_os = "macos")]
            AppEvent::TalkClosed => {
                self.talking = false;
                self.state = SystemState::Idle;
                self.preview.clear();
            }
            AppEvent::Progress { id, done, total } => {
                let d = self.downloads.entry(id).or_default();
                (d.done, d.total) = (done, total);
            }
            AppEvent::Downloaded(id) => {
                self.downloads.remove(&id);
                self.refresh_models();
                self.teach();
                // Dans l'introduction, la coche dans la marge suffit.
                if self.welcome.is_some() {
                    return;
                }
                self.say(format!("{} est prêt", if id == crate::diarize::FILE { "Le modèle d'intervenants".into() } else if id == crate::models::PILOT_FILE { "Le modèle de pilotage".into() } else { self.model_name(&id) }));
            }
            AppEvent::DownloadStopped { id, why } => match why {
                Stopped::Paused => {
                    if let Some(d) = self.downloads.get_mut(&id) {
                        d.paused = true;
                    }
                }
                Stopped::Cancelled => {
                    self.downloads.remove(&id);
                }
                Stopped::Failed(e) => {
                    // Le fichier partiel est gardé : « Reprendre » continue.
                    if let Some(d) = self.downloads.get_mut(&id) {
                        d.paused = true;
                    }
                    self.say_bad(format!("Téléchargement interrompu : {e}"));
                }
            },
            AppEvent::File { name, result } => {
                self.file = match result {
                    Ok(text) => FileJob::Done { name, text },
                    Err(why) => FileJob::Failed { name, why },
                };
            }
            AppEvent::Repos(r) => {
                self.hf_loading = false;
                self.hf = Some(r);
            }
            AppEvent::Files { repo, result } => {
                self.hf_files.insert(repo, result);
            }
            AppEvent::Exported(r) => {
                self.exporting = false;
                if let Some(n) = self.try_or_say(r) {
                    self.say(if n > 1 { format!("{n} enregistrements exportés") } else { format!("{n} enregistrement exporté") });
                }
            }
            AppEvent::Settings(s) => self.s = *s,
        }
    }

    fn on_engine(&mut self, e: EngineEvent) {
        match e {
            EngineEvent::State(st) => {
                if st == SystemState::Recording {
                    self.preview.clear();
                }
                #[cfg(target_os = "macos")]
                {
                    self.talking = self.ctl.as_ref().is_some_and(|c| c.talk.on());
                }
                // Entre deux phrases, le micro se rouvre : la page ne clignote pas.
                let between = self.talking && matches!(st, SystemState::Idle | SystemState::Transcribing);
                self.state = if between { SystemState::Recording } else { st };
            }
            EngineEvent::Level(_) => {}
            EngineEvent::Done(text) => {
                self.preview.clear();
                self.on_said(&text);
                if !text.trim().is_empty() {
                    self.last = text;
                }
                self.refresh_history();
            }
            EngineEvent::Error(e) => {
                self.preview.clear();
                self.say_bad(e);
            }
            EngineEvent::Opened(app) => {
                self.preview.clear();
                self.on_opened(&app);
            }
            EngineEvent::Acted(..) | EngineEvent::Asked(_) => self.preview.clear(),
            EngineEvent::Model => {}
            EngineEvent::Preview(text) => self.preview = text,
            EngineEvent::ModelMissing if self.welcome.is_some() => {}
            EngineEvent::ModelMissing => self.go(Page::Models),
        }
    }

    fn on_session(&mut self, e: SessionEvent) {
        match e {
            SessionEvent::Running(on) => {
                self.session.running = on;
                self.session.stopping = false;
                if on {
                    self.session = SessionView { running: true, started: Some(Instant::now()), ..SessionView::default() };
                }
            }
            SessionEvent::Level(_) => {}
            SessionEvent::Text(t) => self.session.text = t,
            SessionEvent::Diarizing => self.session.diarizing = true,
            SessionEvent::Error(e) => {
                self.session.stopping = false;
                self.session.error = Some(e.clone());
                self.say_bad(e);
            }
            SessionEvent::Done { text, path } => {
                self.session.diarizing = false;
                // La page Sessions s'ouvre sur ce qui vient d'être écrit.
                let name = path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                self.session_open = name.map(|n| (n, text.clone()));
                self.session.text = text;
                self.session.saved = path;
                self.refresh_sessions();
            }
        }
    }

    /// Une fois par seconde : retire le message affiché, relit ce qui bouge.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if self.toast.as_ref().is_some_and(|t| t.until <= Instant::now()) {
            self.toast = None;
            changed = true;
        }
        let can_type = crate::platform::can_type();
        if self.ctl.is_some() && can_type != self.can_type {
            self.can_type = can_type;
            changed = true;
        }
        if self.page == Page::Settings && self.tab == Tab::Help {
            if let Some(c) = &self.ctl {
                let logs = c.log_tail(200);
                changed |= logs != self.logs;
                self.logs = logs;
            }
        }
        let now = crate::platform::local_now();
        if now.day != self.today.day {
            changed = true;
        }
        self.today = now;
        changed |= self.tick_welcome();
        changed || self.session.running
    }

    pub fn copy(&mut self, text: &str, tx: &mut Tx) {
        tx.copy(text.to_string());
        self.say("Copié");
    }
}

/// Combinaison pressée, au format des réglages (« ctrl+shift+p »).
fn combo(ev: &KeyEvent) -> Option<String> {
    let key = match &ev.key {
        Key::Text(t) if t == " " => "space".to_string(),
        Key::Text(t) => {
            let mut c = t.chars();
            let (one, none) = (c.next()?, c.next());
            let one = one.to_ascii_lowercase();
            if none.is_some() || !(one.is_ascii_alphanumeric() || ",./;'".contains(one)) {
                return None;
            }
            one.to_string()
        }
        Key::Command(' ') => "space".into(),
        Key::Command(c) if c.is_ascii_alphanumeric() => c.to_ascii_lowercase().to_string(),
        Key::Function(n) => format!("f{n}"),
        Key::Enter => "enter".into(),
        Key::Tab => "tab".into(),
        Key::Backspace => "backspace".into(),
        Key::Delete => "delete".into(),
        Key::Insert => "insert".into(),
        Key::Home => "home".into(),
        Key::End => "end".into(),
        Key::PageUp => "pageup".into(),
        Key::PageDown => "pagedown".into(),
        Key::Up => "up".into(),
        Key::Down => "down".into(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        _ => return None,
    };
    let command = ev.mods.logo || cfg!(target_os = "macos") && ev.mods.cmd;
    let mods = [(ev.mods.ctrl, "ctrl"), (ev.mods.shift, "shift"), (ev.mods.alt, "alt"), (command, "super")];
    Some(mods.iter().filter(|m| m.0).map(|m| m.1.to_string()).chain([key]).collect::<Vec<_>>().join("+"))
}
