//! Piloter l'ordinateur : une demande, des étapes. Les mains sont ici, les
//! mêmes pour tous ; la tête est un modèle sur ce Mac (`local`) ou un agent
//! branché de l'extérieur (`bridge`) : Claude Code, Codex ou OpenCode.
//!
//! Le garde-fou est dans les mains, pas dans la tête : ce qui envoie, paie ou
//! supprime attend l'appui de la personne, quel que soit celui qui pilote.

pub mod bridge;
pub mod local;
pub mod talk;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::command::{self, App, Key, Shortcut};
use crate::platform::{self, screen};

#[derive(Clone, Debug, PartialEq)]
pub enum PilotEvent {
    /// Ce qui est en train de se faire.
    Step(String),
    /// Attend l'accord de la personne pour ceci.
    Confirm(String),
    /// La main va ici, en points depuis le coin de l'écran principal.
    Point(f64, f64),
    Done(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Open(String),
    Click(usize),
    /// Texte, et le champ où l'écrire si le curseur n'y est pas déjà.
    Write(String, Option<usize>),
    Press(String),
}

/// L'écran tel qu'on le donne à lire, et ce sur quoi on peut agir.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub text: String,
    pub clicks: Vec<usize>,
    pub fields: Vec<usize>,
}

/// Ce que voit et touche celui qui pilote. Les essais ont le leur.
pub trait World: Send + Sync {
    fn look(&self) -> Result<View, String>;
    /// Fait un geste, et dit ce qui s'est passé.
    fn act(&self, act: &Act) -> Result<String, String>;
    fn stopped(&self) -> bool;
    /// Les apps qu'on peut ouvrir.
    fn apps(&self) -> Vec<String>;
}

/// Les touches qu'on peut demander.
pub const KEYS: [&str; 17] = [
    "entree", "tab", "espace", "effacer", "haut", "bas", "gauche", "droite", "page_bas", "page_haut", "tout_selectionner", "copier", "coller", "annuler", "nouveau", "chercher", "nouvel_onglet",
];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub type Tell = Arc<dyn Fn(PilotEvent) + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Waiting,
    Yes,
    No,
}

/// Les vraies mains.
pub struct Hands {
    apps: Mutex<Vec<App>>,
    seen: Mutex<Option<screen::Seen>>,
    /// Dernier texte écrit : ce qu'Entrée enverrait.
    written: Mutex<String>,
    ask: Mutex<Option<Answer>>,
    asked_at: Mutex<Option<Instant>>,
    answered: Condvar,
    stop: AtomicBool,
    /// Après un arrêt, les gestes d'un agent extérieur sont refusés un moment.
    stopped_at: Mutex<Option<Instant>>,
    tell: Tell,
}

/// Sans demande depuis ce temps, le modèle rend sa mémoire.
const IDLE: Duration = Duration::from_secs(300);
/// Un « stop » vaut aussi pour les gestes déjà en route d'un agent extérieur.
const CALM: Duration = Duration::from_secs(20);
/// Le trajet du curseur jusqu'à ce qu'il touche.
pub const REACH: Duration = Duration::from_millis(220);
/// Ce qui a été dit n'était pas un ordre : rien n'a été touché.
const NOT_ASKED: &str = "Je n'ai pas entendu de demande claire, je n'ai rien touché.";
const NO_ACCESS: &str = "Autorise d'abord Flash STT dans Réglages Système > Confidentialité et sécurité > Accessibilité.";
/// Tours de conversation que la tête garde en mémoire.
const REMEMBERED: usize = 6;

impl Hands {
    pub fn new(tell: Tell) -> Self {
        Self {
            apps: Mutex::default(),
            seen: Mutex::default(),
            written: Mutex::default(),
            ask: Mutex::default(),
            asked_at: Mutex::default(),
            answered: Condvar::new(),
            stop: AtomicBool::new(false),
            stopped_at: Mutex::default(),
            tell,
        }
    }

    fn begin(&self) {
        self.stop.store(false, Ordering::Release);
        *lock(&self.stopped_at) = None;
        *lock(&self.seen) = None;
        lock(&self.written).clear();
    }

    pub fn waiting(&self) -> bool {
        lock(&self.ask).is_some()
    }

    /// Depuis quand une réponse est attendue.
    pub fn asked_at(&self) -> Option<Instant> {
        if self.waiting() { *lock(&self.asked_at) } else { None }
    }

    pub fn answer(&self, yes: bool) {
        if let Some(a) = lock(&self.ask).as_mut() {
            *a = if yes { Answer::Yes } else { Answer::No };
        }
        self.answered.notify_all();
    }

    pub fn halt(&self) {
        self.stop.store(true, Ordering::Release);
        *lock(&self.stopped_at) = Some(Instant::now());
        self.answer(false);
    }

    /// Attend l'accord de la personne. Sans réponse, non. Moins d'une minute :
    /// au-delà, bien des agents abandonnent l'appel.
    fn confirm(&self, what: String) -> Result<(), String> {
        *lock(&self.asked_at) = Some(Instant::now());
        *lock(&self.ask) = Some(Answer::Waiting);
        (self.tell)(PilotEvent::Confirm(what));
        let end = Instant::now() + Duration::from_secs(45);
        let mut ask = lock(&self.ask);
        while *ask == Some(Answer::Waiting) && Instant::now() < end {
            ask = self.answered.wait_timeout(ask, Duration::from_millis(250)).unwrap_or_else(PoisonError::into_inner).0;
        }
        let yes = ask.take() == Some(Answer::Yes);
        yes.then_some(()).ok_or_else(|| "La personne n'a pas donné son accord. N'essaie pas autrement.".into())
    }

    /// Montre où l'on va agir, et laisse à l'œil le temps d'y arriver.
    fn reach(&self, id: usize) {
        if let Ok(Some((x, y))) = self.item(id, |i| Ok(i.middle())) {
            (self.tell)(PilotEvent::Point(x, y));
            std::thread::sleep(REACH);
        }
    }

    fn step(&self, what: String) {
        (self.tell)(PilotEvent::Step(what));
    }

    fn front() -> Result<(i32, String), String> {
        if !platform::can_type() {
            return Err(NO_ACCESS.into());
        }
        let (pid, path) = screen::front().ok_or("Aucune app devant : ouvre d'abord une app")?;
        if pid == std::process::id() as i32 {
            return Err("Flash STT est devant et ne se pilote pas lui-même : ouvre d'abord une app".into());
        }
        let name = std::path::Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok((pid, name))
    }
}

fn describe(seen: &screen::Seen) -> View {
    let (mut clicks, mut fields) = (Vec::new(), Vec::new());
    let mut out = format!("App : {}\nFenêtre : {}\n", seen.app, seen.title);
    for line in &seen.lines {
        match line {
            Ok(i) => {
                let item = &seen.items[*i];
                out.push_str(&format!("[{i}] {} « {} »", item.kind, item.label));
                match item.kind {
                    "champ" => fields.push(*i),
                    "mot de passe" => {}
                    _ => clicks.push(*i),
                }
                if item.kind == "champ" {
                    out.push_str(&if item.value.is_empty() { " (vide)".into() } else { format!(" contient « {} »", item.value) });
                }
            }
            Err(text) => out.push_str(text),
        }
        out.push('\n');
    }
    if seen.lines.is_empty() {
        out.push_str("(rien de lisible dans cette fenêtre)\n");
    }
    View { text: out, clicks, fields }
}

impl World for Hands {
    fn apps(&self) -> Vec<String> {
        lock(&self.apps).iter().map(|a| a.shown().to_string()).collect()
    }

    fn look(&self) -> Result<View, String> {
        let (pid, app) = Self::front()?;
        let seen = screen::read(pid, app)?;
        let view = describe(&seen);
        *lock(&self.seen) = Some(seen);
        Ok(view)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire) || lock(&self.stopped_at).is_some_and(|t| t.elapsed() < CALM)
    }

    fn act(&self, act: &Act) -> Result<String, String> {
        if self.stopped() {
            return Err("La personne a tout arrêté. Ne fais plus rien.".into());
        }
        let done = match act {
            Act::Open(name) => {
                let app = command::find(&format!("ouvre {name}"), &lock(&self.apps)).cloned().ok_or_else(|| format!("Aucune app installée ne s'appelle « {name} »"))?;
                self.step(format!("J'ouvre {}", app.name));
                platform::open_app(&app.target)?;
                screen::wait_for(&app)?;
                format!("{} est ouverte", app.name)
            }
            Act::Click(id) => {
                let (pid, _) = Self::front()?;
                let (label, kind) = self.item(*id, |i| Ok((i.label.clone(), i.kind)))?;
                self.reach(*id);
                if command::risky(&label) && kind != "ligne" {
                    self.confirm(format!("Cliquer sur « {label} » ?"))?;
                    // Répondre ne prend pas le focus, mais la personne a pu bouger.
                    if Self::front()?.0 != pid {
                        return Err("Une autre app est passée devant : regarde à nouveau l'écran".into());
                    }
                }
                self.step(format!("Je clique sur « {label} »"));
                self.item(*id, screen::Item::click)?;
                format!("Cliqué sur « {label} »")
            }
            Act::Write(text, id) => {
                Self::front()?;
                if let Some(id) = id {
                    let kind = self.item(*id, |i| Ok(i.kind))?;
                    if kind != "champ" {
                        return Err(format!("[{id}] n'est pas un champ où écrire"));
                    }
                    self.reach(*id);
                    self.item(*id, screen::Item::click)?;
                    std::thread::sleep(Duration::from_millis(120));
                }
                if screen::focused().is_none() {
                    return Err("Le curseur n'est dans aucun champ : donne le numéro du champ".into());
                }
                // Un retour à la ligne enverrait le message dans bien des apps.
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                self.step(format!("J'écris « {text} »"));
                platform::insert_direct(&text)?;
                lock(&self.written).clone_from(&text);
                format!("Écrit « {text} »")
            }
            Act::Press(name) => {
                Self::front()?;
                self.press(name)?
            }
        };
        std::thread::sleep(Duration::from_millis(450));
        Ok(done)
    }
}

impl Hands {
    fn item<T>(&self, id: usize, f: impl FnOnce(&screen::Item) -> Result<T, String>) -> Result<T, String> {
        let seen = lock(&self.seen);
        f(seen.as_ref().and_then(|s| s.items.get(id)).ok_or_else(|| format!("[{id}] n'existe pas à l'écran"))?)
    }

    fn press(&self, name: &str) -> Result<String, String> {
        let field = screen::focused();
        let searching = field.as_ref().is_some_and(|(label, search)| {
            *search || command::plain(label).split(' ').any(|w| ["recherche", "rechercher", "search", "adresse", "address", "url", "chercher"].contains(&w))
        });
        // Entrée envoie, Effacer jette, Espace appuie sur le bouton choisi.
        let ask = match name {
            "entree" if !searching => {
                let text = lock(&self.written).clone();
                Some(if text.is_empty() { "Appuyer sur Entrée ?".into() } else { format!("Valider « {text} » ?") })
            }
            "effacer" | "espace" if field.is_none() => Some(format!("Appuyer sur {name} ?")),
            _ => None,
        };
        if let Some(what) = ask {
            let (pid, _) = Self::front()?;
            self.confirm(what)?;
            if Self::front()?.0 != pid {
                return Err("Une autre app est passée devant : regarde à nouveau l'écran".into());
            }
        }
        self.step(format!("J'appuie sur {}", name.replace('_', " ")));
        match name {
            "entree" => screen::press(Key::Enter),
            "tab" => screen::press(Key::Tab),
            "espace" => screen::press(Key::Space),
            "effacer" => screen::press(Key::Delete),
            "haut" => screen::press(Key::Up),
            "bas" => screen::press(Key::Down),
            "gauche" => screen::press(Key::Left),
            "droite" => screen::press(Key::Right),
            "page_bas" => screen::press(Key::PageDown),
            "page_haut" => screen::press(Key::PageUp),
            "tout_selectionner" => screen::shortcut(Shortcut::SelectAll),
            "copier" => screen::shortcut(Shortcut::Copy),
            "coller" => screen::shortcut(Shortcut::Paste),
            "annuler" => screen::shortcut(Shortcut::Undo),
            "nouveau" => screen::shortcut(Shortcut::NewWindow),
            "chercher" => screen::shortcut(Shortcut::Find),
            "nouvel_onglet" => screen::shortcut(Shortcut::NewTab),
            other => Err(format!("Touche inconnue : {other}")),
        }?;
        Ok(format!("Appuyé sur {name}"))
    }
}

/// La conversation, telle qu'on la donne à lire à la tête.
fn before(past: &[(String, String)]) -> String {
    past.iter().map(|(asked, end)| format!("- « {asked} » → {end}\n")).collect()
}

/// Qui réfléchit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brain {
    Local,
    Claude,
    Codex,
    OpenCode,
}

pub struct Pilot {
    pub hands: Arc<Hands>,
    root: PathBuf,
    running: AtomicBool,
    server: Mutex<Option<local::Server>>,
    /// Demandes finies, pour savoir si une autre est venue depuis.
    turns: AtomicU64,
    agent: Mutex<Option<std::process::Child>>,
    /// Le réglage « Laisser un agent piloter ».
    open_door: Arc<AtomicBool>,
    /// Ce qui a été demandé dans cette conversation, et ce qui en est sorti.
    past: Mutex<Vec<(String, String)>>,
    /// Dernier geste venu d'un agent extérieur.
    last_touch: Mutex<Option<Instant>>,
    tell: Tell,
}

impl Pilot {
    pub fn new(root: PathBuf, tell: Tell) -> Arc<Self> {
        Arc::new(Self {
            hands: Arc::new(Hands::new(Arc::clone(&tell))),
            root,
            running: AtomicBool::new(false),
            server: Mutex::default(),
            turns: AtomicU64::new(0),
            agent: Mutex::default(),
            open_door: Arc::default(),
            past: Mutex::default(),
            last_touch: Mutex::default(),
            tell,
        })
    }

    pub fn running(&self) -> bool {
        let touching = lock(&self.last_touch).is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        self.running.load(Ordering::Acquire) || self.hands.waiting() || touching && !self.hands.stopped()
    }

    /// Un agent extérieur se sert des mains, sans que l'app l'ait lancé.
    fn touched(&self) {
        *lock(&self.last_touch) = Some(Instant::now());
        if lock(&self.hands.apps).is_empty() {
            self.learn_apps();
        }
        // Un ancien « stop » ne vaut plus pour une demande faite plus tard.
        if !self.running.load(Ordering::Acquire) && lock(&self.hands.stopped_at).is_none_or(|t| t.elapsed() >= CALM) {
            self.hands.stop.store(false, Ordering::Release);
        }
    }

    /// Ouvre ou ferme la porte aux agents extérieurs.
    pub fn let_agents_in(self: &Arc<Self>, on: bool) {
        self.open_door.store(on, Ordering::Release);
        if on {
            bridge::listen(self);
        }
    }

    pub fn door_open(&self) -> bool {
        self.open_door.load(Ordering::Acquire) || self.running.load(Ordering::Acquire)
    }

    /// Une nouvelle conversation ne sait rien de la précédente.
    pub fn forget(&self) {
        lock(&self.past).clear();
    }

    fn remember(&self, request: String, end: String) {
        let mut past = lock(&self.past);
        past.push((request, end));
        let extra = past.len().saturating_sub(REMEMBERED);
        past.drain(..extra);
    }

    /// Fait ce qui est demandé, dans un fil à part. Une demande à la fois.
    pub fn start(self: &Arc<Self>, request: String, brain: Brain) {
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        // Sans l'accord, aucun geste ne marchera : on le dit, on n'essaie pas.
        if !platform::can_type() {
            self.running.store(false, Ordering::Release);
            (self.tell)(PilotEvent::Failed(NO_ACCESS.into()));
            return;
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            me.hands.begin();
            me.learn_apps();
            (me.tell)(PilotEvent::Step(format!("J'ai compris : « {} »", request.trim())));
            let started = Instant::now();
            let before = before(&lock(&me.past));
            let mut request = request;
            let done = match brain {
                Brain::Local => me.think_here(&mut request, &before),
                Brain::Claude | Brain::Codex | Brain::OpenCode => bridge::hand_over(&me, brain, &request, &before),
            };
            let stopped = me.hands.stop.load(Ordering::Acquire);
            // Une phrase en l'air n'éclaire pas la demande suivante.
            let heard_nothing = done.as_ref().is_err_and(|e| e == NOT_ASKED);
            if !heard_nothing {
            me.remember(request, match &done {
                _ if stopped => "arrêté par la personne".into(),
                Ok(said) => format!("fait : {said}"),
                Err(why) => format!("pas fait : {why}"),
            });
            }
            me.running.store(false, Ordering::Release);
            me.rest_later();
            log::info!("pilotage {brain:?} fini en {} ms, réussi : {}", started.elapsed().as_millis(), done.is_ok());
            (me.tell)(match done {
                _ if stopped => PilotEvent::Failed("Arrêté".into()),
                Ok(said) => PilotEvent::Done(said),
                Err(why) => PilotEvent::Failed(why),
            });
        });
    }

    /// Rend la mémoire du modèle après un moment sans demande.
    fn rest_later(self: &Arc<Self>) {
        let turn = self.turns.fetch_add(1, Ordering::AcqRel) + 1;
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(IDLE);
            if me.turns.load(Ordering::Acquire) == turn && !me.running.load(Ordering::Acquire) {
                *lock(&me.server) = None;
            }
        });
    }

    fn learn_apps(&self) {
        *lock(&self.hands.apps) = platform::list_apps();
    }

    /// `request` ressort complétée : c'est elle qu'on garde en mémoire.
    fn think_here(&self, request: &mut String, before: &str) -> Result<String, String> {
        let mut server = lock(&self.server);
        if !server.as_mut().is_some_and(local::Server::alive) {
            *server = Some(local::Server::start(&local::model(&self.root.join("models")).ok_or("Télécharge d'abord le modèle de pilotage dans Réglages > Piloter")?)?);
        }
        let server = server.as_ref().ok_or("Le modèle ne démarre pas")?;
        *request = local::meant(server, request, before)?.ok_or(NOT_ASKED)?;
        local::run(server, &*self.hands, request)
    }

    pub fn stop(&self) {
        self.hands.halt();
        if let Some(mut child) = lock(&self.agent).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// À la sortie de l'app : rien ne doit rester derrière.
    pub fn shut_down(&self) {
        self.stop();
        if let Ok(mut s) = self.server.try_lock() {
            *s = None;
        }
        bridge::forget(&self.root);
    }
}
