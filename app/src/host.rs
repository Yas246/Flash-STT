//! Assemblage : fenêtre, overlay, pastille de session, icône près de
//! l'horloge, raccourcis globaux. Aucun travail long sur le fil de Rune.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::Thread;
use std::time::{Duration, Instant};

use rune::{
    App, AppHandle, AppSpec, CloseResponse, GlobalShortcutEvent, Key, KeyEvent, LoginItemOptions, LoginItemStatus, OverlayHandle,
    OverlayPlacement, OverlaySpec, Shortcut, ShortcutId, ShortcutPhase, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx,
};

use crate::APP_ID;
use crate::controller::{AppEmitter, AppEvent, Controller, Paths};
use crate::engine::EngineEvent;
use crate::platform::Settings as Window;
use crate::session::SessionEvent;
use crate::settings::{RecordMode, Settings};
use crate::sounds::SoundKind;
use crate::state::SystemState;
use crate::ui::guide::{self, Guide};
use crate::ui::pointer::{self, Mark};
use crate::ui::overlay::{self, Hud, Pill};
use crate::ui::stage::{STEP_MS, Wave};
use crate::ui::{Host, Hotkey, Ui, kit, samples, shell, theme};

/// Ajouté à la commande de démarrage automatique : distingue un lancement
/// par le système d'un lancement à la main.
const AUTOSTART: &str = "--autostart";
/// Au-delà, une réponse ne tient pas sur les deux lignes de la bande.
#[cfg(target_os = "macos")]
const IN_BAND: usize = 110;
const FADE: Duration = Duration::from_millis(140);
/// Le micro n'a rien envoyé depuis la dernière mesure.
const SILENT: u32 = u32::MAX;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Desktop {
    app: AppHandle<Ui>,
    hud: OverlayHandle<Hud>,
    pill: OverlayHandle<Pill>,
    tray: Mutex<Option<Tray>>,
    ctl: OnceLock<Arc<Controller>>,
    hotkeys: Mutex<Vec<ShortcutId>>,
    escape: Mutex<Option<ShortcutId>>,
    /// Touche de dictée encore enfoncée (mode « touche maintenue »).
    held: AtomicBool,
    /// Numéro du dernier message d'overlay : un ancien minuteur ne cache pas
    /// un message plus récent.
    notice: AtomicU64,
    level: AtomicU32,
    probe_level: AtomicU32,
    wave: Wave,
    probe: Wave,
    guide: OverlayHandle<Guide>,
    /// Le curseur de celui qui pilote, et où il est.
    pointer: OverlayHandle<Mark>,
    pointed: Mutex<Option<(f64, f64)>>,
    /// Une réponse trop longue pour la bande.
    note: OverlayHandle<Mark>,
    noted: AtomicU64,
    /// La bande « glisse Flash STT » suit la fenêtre des réglages.
    guiding: AtomicBool,
    ticker: OnceLock<Thread>,
}

impl Desktop {
    fn ctl(&self) -> Option<&Arc<Controller>> {
        self.ctl.get()
    }

    // ---- Événements ----

    fn on_event(self: &Arc<Self>, e: AppEvent) {
        match &e {
            AppEvent::Engine(EngineEvent::Level(v)) | AppEvent::Session(SessionEvent::Level(v)) => return louder(&self.level, *v),
            AppEvent::Probe(v) => return louder(&self.probe_level, *v),
            AppEvent::Engine(EngineEvent::State(st)) => self.show_state(*st),
            AppEvent::Engine(EngineEvent::Preview(text)) => {
                let text = text.clone();
                self.wave.read();
                if self.talking() {
                    if let Some(c) = self.ctl() {
                        #[cfg(target_os = "macos")]
                        if !text.trim().is_empty() {
                            c.talk.touch();
                        }
                        // Ce qui se fait reste lisible pendant qu'on parle.
                        if self.busy(c) {
                            return;
                        }
                    }
                    self.notice.fetch_add(1, Ordering::Relaxed);
                }
                self.hud.update(move |h, _| {
                    if h.talk && !text.is_empty() {
                        h.notice = None;
                    }
                    h.preview = text;
                });
            }
            #[cfg(target_os = "macos")]
            AppEvent::Engine(EngineEvent::Opened(_) | EngineEvent::Acted(..)) if self.talking() => {
                if let Some(c) = self.ctl() {
                    c.talk.touch();
                }
                match &e {
                    AppEvent::Engine(EngineEvent::Opened(app)) => self.flash(app, "s'ouvre".into(), false),
                    AppEvent::Engine(EngineEvent::Acted(what, how)) => self.flash(what, (*how).into(), false),
                    _ => {}
                }
            }
            AppEvent::Engine(EngineEvent::Opened(app)) => self.flash(app, "s'ouvre".into(), false),
            #[cfg(target_os = "macos")]
            AppEvent::Engine(EngineEvent::Asked(request)) => {
                if let Some(c) = self.ctl() {
                    use crate::pilot::talk::Said;
                    let busy = c.pilot.running();
                    match c.talk_heard(request) {
                        // Ce qui attend son tour se dit, sinon on répète.
                        Said::Ask(what) if busy => {
                            self.show("", format!("Ensuite : « {what} »"), true, Duration::from_secs(90));
                            self.hud.update(|h, _| h.calm = true);
                        }
                        // Tout de suite, avant que celui qui pilote ne démarre.
                        Said::Ask(what) if c.pilot.running() => {
                            self.show("", format!("J'ai compris : « {what} »"), true, Duration::from_secs(90));
                            self.hud.update(|h, _| h.calm = true);
                        }
                        // Rien n'est jamais ignoré en silence.
                        Said::Nothing if !busy && !c.pilot.hands.waiting() => {
                            let why = if request.trim().is_empty() {
                                "Je n'ai pas bien entendu, redis-le.".to_string()
                            } else {
                                format!("J'ai entendu « {} », je n'ai rien fait. Dis-moi quoi faire en une phrase.", request.trim())
                            };
                            self.show("", why, true, Duration::from_secs(4));
                        }
                        _ => {}
                    }
                    self.hud.update(|h, _| h.preview.clear());
                }
            }
            #[cfg(target_os = "macos")]
            AppEvent::Pilot(e) => return self.on_pilot(e),
            #[cfg(target_os = "macos")]
            AppEvent::TalkClosed => self.on_talk_closed(),
            AppEvent::Engine(EngineEvent::Acted(what, how)) => self.flash(what, (*how).into(), false),
            AppEvent::Engine(EngineEvent::Done(_)) if self.talking() => self.hud.update(|h, _| h.preview.clear()),
            // On dicte depuis une autre app : la fenêtre de Flash STT, qui dit
            // aussi l'erreur, est souvent fermée.
            AppEvent::Engine(EngineEvent::Error(why)) => self.flash("Problème", why.clone(), true),
            AppEvent::Engine(EngineEvent::ModelMissing) => {
                #[cfg(target_os = "macos")]
                if let Some(c) = self.ctl() {
                    c.talk_close();
                }
                self.app.open();
                self.app.focus();
            }
            _ => {}
        }
        let tray = matches!(e, AppEvent::Engine(EngineEvent::State(_)) | AppEvent::Settings(_) | AppEvent::Downloaded(_));
        let me = Arc::clone(self);
        self.app.update(move |s, tx| {
            if s.welcome.is_some() {
                tx.instant();
            }
            s.on_event(e);
            if tray {
                me.refresh_tray(s);
            }
        });
    }

    fn talking(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.ctl().is_some_and(|c| c.talk.on());
        #[cfg(not(target_os = "macos"))]
        false
    }

    #[cfg_attr(not(target_os = "macos"), allow(clippy::unused_self))]
    fn busy(&self, _c: &Controller) -> bool {
        #[cfg(target_os = "macos")]
        return _c.pilot.running();
        #[cfg(not(target_os = "macos"))]
        false
    }

    fn show_state(&self, st: SystemState) {
        // En conversation, le micro se ferme et se rouvre entre deux phrases :
        // la bande, elle, ne bouge pas.
        if self.talking() && matches!(st, SystemState::Recording | SystemState::Transcribing | SystemState::Idle) {
            #[cfg(target_os = "macos")]
            if let (SystemState::Idle, Some(c)) = (st, self.ctl()) {
                c.talk_listen();
            }
            self.hud.update(move |h, _| {
                h.talk = true;
                h.state = SystemState::Recording;
            });
            self.hud.fade_in(FADE);
            if let Some(t) = self.ticker.get() {
                t.unpark();
            }
            return;
        }
        self.notice.fetch_add(1, Ordering::Relaxed);
        self.hud.update(move |h, _| {
            if st == SystemState::Recording {
                h.preview.clear();
            }
            h.state = st;
            h.notice = None;
            h.talk = false;
        });
        match st {
            // Pendant l'introduction, la page montre déjà la voix et les mots.
            SystemState::Recording | SystemState::Transcribing if !self.ctl().is_some_and(|c| c.engine.rehearsing()) => self.hud.fade_in(FADE),
            _ => self.hud.fade_out(FADE),
        }
        if st == SystemState::Session {
            self.pill.update(|p, _| p.seconds = 0);
            self.pill.fade_in(FADE);
        } else {
            self.pill.fade_out(FADE);
        }
        if let Some(t) = self.ticker.get() {
            t.unpark();
        }
    }

    /// Message bref dans l'overlay : 2,5 s, le double pour lire un problème.
    fn flash(self: &Arc<Self>, what: &str, how: String, bad: bool) {
        self.show(what, how, bad, Duration::from_millis(if bad { 5000 } else { 3500 }));
    }

    fn show(self: &Arc<Self>, what: &str, how: String, bad: bool, long: Duration) {
        let id = self.notice.fetch_add(1, Ordering::Relaxed) + 1;
        let what = what.to_string();
        self.hud.update(move |h, _| {
            h.notice = Some((what, how));
            h.bad = bad;
            h.calm = false;
            h.done = false;
            h.preview.clear();
        });
        self.hud.fade_in(FADE);
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(long);
            if me.notice.load(Ordering::Relaxed) == id {
                me.put_away();
            }
        });
    }

    /// Le message est lu : la bande s'en va, ou se remet à écouter.
    fn put_away(&self) {
        if self.talking() {
            self.hud.update(|h, _| h.notice = None);
        } else {
            self.hud.fade_out(FADE);
        }
    }

    // ---- Raccourcis ----

    /// Sur Mac, le raccourci principal parle au Mac ; dicter a le sien. Pendant
    /// l'introduction, il sert à la leçon.
    fn main_key(self: &Arc<Self>, ui: &mut Ui, phase: ShortcutPhase) {
        #[cfg(target_os = "macos")]
        if phase == ShortcutPhase::Pressed {
            ui.teach();
            if self.ctl().is_some_and(|c| !c.pressing() && !c.engine.rehearsing()) {
                // Une touche gardée enfoncée ne rouvre pas ce qu'elle a fermé.
                if !self.held.swap(true, Ordering::AcqRel) {
                    self.pilot_key();
                }
                return;
            }
        }
        self.dictation_key(ui, phase);
    }

    fn dictation_key(self: &Arc<Self>, ui: &mut Ui, phase: ShortcutPhase) {
        let Some(c) = self.ctl() else { return };
        let mode = c.settings().record_mode;
        let state = c.engine.state();
        match phase {
            ShortcutPhase::Released => {
                self.held.store(false, Ordering::Release);
                if self.talking() {
                    return;
                }
                if mode == RecordMode::PushToTalk && state == SystemState::Recording {
                    c.stop();
                }
            }
            ShortcutPhase::Pressed => {
                if self.held.swap(true, Ordering::AcqRel) && mode == RecordMode::PushToTalk {
                    return; // répétition automatique de la touche
                }
                // On ne dicte pas pendant une conversation : on la finit d'abord.
                #[cfg(target_os = "macos")]
                if c.talk.on() {
                    c.talk_close();
                    return;
                }
                ui.teach();
                if c.pressing() {
                    if !ui.pressed() {
                        crate::sounds::play(SoundKind::Reject);
                        self.flash("Pas encore", "Finis l'introduction ou passe-la".into(), false);
                    }
                    return;
                }
                if c.engine.just_obeyed() {
                    return;
                }
                if state == SystemState::Paused {
                    crate::sounds::play(SoundKind::Reject);
                    let keys = c.settings().hotkey_pause.split('+').map(kit::key_name).collect::<Vec<_>>().join(" + ");
                    self.flash("En pause", format!("{keys} pour reprendre"), false);
                    return;
                }
                if mode != RecordMode::PushToTalk {
                    c.toggle_recording();
                    return;
                }
                let (me, c) = (Arc::clone(self), Arc::clone(c));
                std::thread::spawn(move || {
                    // Relâchée pendant l'ouverture du micro : on arrête aussitôt.
                    c.engine.ask(false);
                    if c.engine.request_start().is_ok() && !me.held.load(Ordering::Acquire) {
                        let _ = c.engine.request_stop();
                    }
                });
            }
        }
    }

    /// Un appui ouvre la conversation. Ensuite, il accepte ce qui est proposé,
    /// arrête ce qui se fait, ou finit la conversation.
    #[cfg(target_os = "macos")]
    fn pilot_key(self: &Arc<Self>) {
        let Some(c) = self.ctl() else { return };
        if c.pilot.hands.waiting() {
            c.pilot.hands.answer(true);
        } else if c.pilot.running() {
            c.talk.clear();
            c.pilot.stop();
        } else if c.talk.on() {
            c.talk_close();
        } else if c.engine.state() == SystemState::Recording {
            c.stop();
        } else if c.engine.state() != SystemState::Idle {
            self.flash("Pas maintenant", "Flash STT est en pause ou occupé".into(), false);
        } else if !c.engine.just_obeyed() {
            c.talk_open();
        }
    }

    /// Échap, en conversation : non, stop, puis fini.
    #[cfg(target_os = "macos")]
    fn talk_escape(c: &Arc<Controller>) {
        if c.pilot.hands.waiting() {
            c.pilot.hands.answer(false);
        } else if c.pilot.running() {
            c.talk.clear();
            c.pilot.stop();
        } else {
            c.talk_close();
        }
    }

    #[cfg(target_os = "macos")]
    fn on_talk_closed(self: &Arc<Self>) {
        self.capture_escape(false);
        self.notice.fetch_add(1, Ordering::Relaxed);
        self.hud.fade_out(FADE);
        self.hud.update(|h, _| h.preview.clear());
        self.pointer.fade_out(FADE);
        *lock(&self.pointed) = None;
        self.put_note_away(Duration::from_secs(8));
    }

    /// Amène le curseur de l'app jusqu'à ce point.
    #[cfg(target_os = "macos")]
    fn point(self: &Arc<Self>, to: (f64, f64)) {
        let from = lock(&self.pointed).replace(to);
        let me = Arc::clone(self);
        let place = move |x: f64, y: f64| {
            let (width, height) = pointer::SIZE;
            me.pointer.set_placement(Some(OverlayPlacement::Rect { x: x as f32 - pointer::TIP.0, y: y as f32 - pointer::TIP.1, width, height }));
        };
        let Some(from) = from else {
            place(to.0, to.1);
            self.pointer.fade_in(FADE);
            return;
        };
        std::thread::spawn(move || {
            const STEPS: u32 = 12;
            for i in 1..=STEPS {
                let left = 1.0 - f64::from(i) / f64::from(STEPS);
                let t = 1.0 - left * left * left;
                place(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                std::thread::sleep(crate::pilot::REACH / (STEPS + 1));
            }
        });
    }

    #[cfg(target_os = "macos")]
    fn put_note_away(self: &Arc<Self>, after: Duration) {
        let (me, id) = (Arc::clone(self), self.noted.load(Ordering::Relaxed));
        std::thread::spawn(move || {
            std::thread::sleep(after);
            if me.noted.load(Ordering::Relaxed) == id {
                me.note.fade_out(FADE);
            }
        });
    }

    /// Une réponse courte tient dans la bande ; une longue se pose à l'écran et
    /// y reste jusqu'à la demande suivante.
    #[cfg(target_os = "macos")]
    fn tell(self: &Arc<Self>, said: &str) {
        crate::sounds::play(SoundKind::Done);
        if said.chars().count() <= IN_BAND {
            self.show("", said.to_string(), true, Duration::from_secs(6));
            return;
        }
        self.noted.fetch_add(1, Ordering::Relaxed);
        let text = said.to_string();
        self.note.update(move |n, _| n.said = text);
        self.note.fade_in(FADE);
        self.show("", "C'est fait, la réponse est en haut à droite.".into(), true, Duration::from_secs(4));
        if !self.talking() {
            self.put_note_away(Duration::from_secs(20));
        }
    }

    /// Ce que fait celui qui pilote se lit toujours dans la bande.
    #[cfg(target_os = "macos")]
    fn on_pilot(self: &Arc<Self>, e: &crate::pilot::PilotEvent) {
        use crate::pilot::PilotEvent;
        let long = Duration::from_secs(90);
        let keys = || self.ctl().map(|c| c.settings().hotkey.split('+').map(kit::key_name).collect::<Vec<_>>().join(" + ")).unwrap_or_default();
        match e {
            PilotEvent::Point(x, y) => return self.point((*x, *y)),
            PilotEvent::Step(what) => {
                self.put_note_away(Duration::ZERO);
                self.capture_escape(true);
                self.show("", what.clone(), true, long);
            }
            PilotEvent::Confirm(what) => {
                crate::sounds::play(SoundKind::Resume);
                if let Some(c) = self.ctl() {
                    c.talk_ask();
                }
                self.show("", if self.talking() { format!("{what} Dis « c'est d'accord », ou non.") } else { format!("{what} {} pour accepter, Échap pour refuser.", keys()) }, true, long);
            }
            PilotEvent::Done(said) => {
                self.capture_escape(false);
                self.tell(said);
            }
            PilotEvent::Failed(why) => {
                self.capture_escape(false);
                crate::sounds::play(SoundKind::Reject);
                self.show("", why.clone(), true, Duration::from_secs(6));
            }
        }
        // Un agent extérieur ne dit pas qu'il a fini : on le voit à son silence.
        if let (PilotEvent::Step(_) | PilotEvent::Confirm(_), Some(c)) = (e, self.ctl()) {
            let (me, pilot, id) = (Arc::clone(self), Arc::clone(&c.pilot), self.notice.load(Ordering::Relaxed));
            std::thread::spawn(move || {
                while pilot.running() {
                    std::thread::sleep(Duration::from_millis(500));
                }
                if me.notice.load(Ordering::Relaxed) == id {
                    me.capture_escape(false);
                    me.pointer.fade_out(FADE);
                    *lock(&me.pointed) = None;
                    me.put_away();
                }
            });
        }
        // En cours, fini, ou à toi de répondre : chacun a son signe.
        let (calm, done) = (matches!(e, PilotEvent::Step(_)), matches!(e, PilotEvent::Done(_)));
        self.hud.update(move |h, _| (h.calm, h.done) = (calm, done));
        if let (PilotEvent::Done(_) | PilotEvent::Failed(_), Some(c)) = (e, self.ctl()) {
            self.pointer.fade_out(FADE);
            *lock(&self.pointed) = None;
            c.talk_next();
        }
    }

    fn drop_hotkeys(&self) {
        for id in lock(&self.hotkeys).drain(..) {
            if let Err(e) = self.app.unregister_shortcut(id) {
                log::warn!("Raccourci non libéré : {e}");
            }
        }
    }

    /// Inscrit les trois raccourcis. Un raccourci refusé n'empêche pas les
    /// autres ; le premier refus est renvoyé.
    fn take_hotkeys(self: &Arc<Self>, s: &Settings) -> Result<(), String> {
        self.drop_hotkeys();
        let mut first = Ok(());
        let mut all = vec![(Hotkey::Record, &s.hotkey), (Hotkey::Pause, &s.hotkey_pause), (Hotkey::Session, &s.hotkey_session)];
        if cfg!(target_os = "macos") {
            all.push((Hotkey::Dictate, &s.hotkey_dictate));
        }
        for (which, combo) in all {
            let done = combo.parse::<Shortcut>().map_err(|e| e.to_string()).and_then(|sc| {
                let me = Arc::clone(self);
                match which {
                    Hotkey::Record => self.app.register_hold_shortcut(sc, move |s: &mut Ui, e: GlobalShortcutEvent, _: &mut Tx| me.main_key(s, e.phase)),
                    Hotkey::Pause => self.app.register_shortcut(sc, move |_, _| {
                        if let Some(c) = me.ctl() {
                            c.toggle_pause();
                        }
                    }),
                    Hotkey::Dictate => self.app.register_hold_shortcut(sc, move |s: &mut Ui, e: GlobalShortcutEvent, _: &mut Tx| me.dictation_key(s, e.phase)),
                    Hotkey::Session => self.app.register_shortcut(sc, move |_, _| {
                        if let Some(c) = me.ctl() {
                            c.session_toggle();
                        }
                    }),
                }
                .map_err(|e| e.to_string())
            });
            match done {
                Ok(id) => lock(&self.hotkeys).push(id),
                Err(e) => {
                    log::warn!("raccourci {combo} : {e}");
                    if first.is_ok() {
                        let keys = combo.split('+').map(kit::key_name).collect::<Vec<_>>().join(" + ");
                        first = Err(format!("{keys} est refusé par le système ou déjà pris par une autre app. Choisis un autre raccourci."));
                    }
                }
            }
        }
        first
    }

    /// Échap n'est pris que pendant un enregistrement.
    fn capture_escape(self: &Arc<Self>, on: bool) {
        // En conversation, il reste pris du début à la fin.
        let on = on || self.talking();
        let me = Arc::clone(self);
        self.app.update_if(move |_, _| {
            if let Some(id) = lock(&me.escape).take() {
                if let Err(e) = me.app.unregister_shortcut(id) {
                    log::warn!("Échap non libéré : {e}");
                }
            }
            if on {
                let hit = Arc::clone(&me);
                let taken = "escape".parse::<Shortcut>().map_err(|e| e.to_string()).and_then(|sc| {
                    me.app
                        .register_shortcut(sc, move |_, _| {
                            #[cfg(target_os = "macos")]
                            if let Some(c) = hit.ctl().filter(|c| c.talk.on()) {
                                Self::talk_escape(c);
                                return;
                            }
                            #[cfg(target_os = "macos")]
                            if let Some(c) = hit.ctl().filter(|c| c.pilot.running()) {
                                // Échap refuse ce qui est proposé, sinon arrête.
                                if c.pilot.hands.waiting() { c.pilot.hands.answer(false) } else { c.pilot.stop() }
                                return;
                            }
                            if let Some(c) = hit.ctl().filter(|c| c.engine.state() == SystemState::Recording) {
                                c.cancel_recording();
                            }
                        })
                        .map_err(|e| e.to_string())
                });
                match taken {
                    Ok(id) => *lock(&me.escape) = Some(id),
                    Err(e) => log::warn!("Échap indisponible : {e}"),
                }
            }
            false
        });
    }

    // ---- Overlay et icône ----

    fn place(&self, s: &Settings) {
        let (edge, align) = overlay::placement(&s.overlay_position);
        self.hud.set_edge(edge);
        self.hud.set_align(align, 16.0);
        let side = align;
        let (edge, align) = overlay::placement(&s.session_pill_position);
        self.pill.set_edge(edge);
        self.pill.set_align(align, 16.0);
        let (accent, theme, bar) = (s.accent.clone(), s.theme.clone(), s.meter_style == "bar");
        let look = theme::Style::from_id(&s.look);
        self.pill.update({
            let (accent, theme) = (accent.clone(), theme.clone());
            move |p, _| {
                p.accent = accent;
                p.theme = theme;
                p.look = look;
            }
        });
        for mark in [&self.pointer, &self.note] {
            let (accent, theme) = (accent.clone(), theme.clone());
            mark.update(move |m, _| {
                m.accent = accent;
                m.theme = theme;
                m.look = look;
            });
        }
        self.guide.update({
            let (accent, theme) = (accent.clone(), theme.clone());
            move |g, _| {
                g.accent = accent;
                g.theme = theme;
                g.look = look;
            }
        });
        self.hud.update(move |h, _| {
            h.accent = accent;
            h.theme = theme;
            h.look = look;
            h.meter_bar = bar;
            h.align = side;
        });
    }

    /// Pose la bande au bas de la fenêtre des réglages, sous la liste, et la
    /// retire dès qu'on regarde ailleurs. L'accord donné, Flash STT revient.
    fn follow_settings(&self, seen: &mut Option<Window>) {
        use crate::platform::{can_type, mouse_down, settings_window};
        if can_type() {
            self.stop_guide();
            self.app.open();
            self.app.focus();
            return;
        }
        let now = settings_window();
        // Pendant le geste, rien ne bouge sous la main.
        if *seen == Some(now) || mouse_down() {
            return;
        }
        let before = seen.replace(now);
        match now {
            Window::Front([x, y, w, h]) => {
                let (width, height) = guide::SIZE;
                let gap = 14.0 - guide::EDGE;
                self.guide.set_placement(Some(OverlayPlacement::Rect { x: (x + w) as f32 - width - gap, y: (y + h) as f32 - height - gap, width, height }));
                self.guide.show();
            }
            // Ouverts derrière une autre fenêtre : on les amène devant, une fois.
            Window::Behind if !matches!(before, Some(Window::Front(_))) => {
                self.guide.hide();
                crate::platform::open_typing_settings();
            }
            // Refermés sans accord : on arrête de les chercher.
            Window::Closed if before.is_some_and(|b| b != Window::Closed) => self.stop_guide(),
            _ => self.guide.hide(),
        }
    }

    fn stop_guide(&self) {
        self.guiding.store(false, Ordering::Relaxed);
        self.guide.hide();
    }

    fn refresh_tray(&self, s: &Ui) {
        let slot = lock(&self.tray);
        let Some(tray) = slot.as_ref() else { return };
        tray.set_menu(tray_menu(s));
        if let Err(e) = tray.set_icon(tray_icon(s.state)) {
            log::warn!("icône : {e}");
        }
        tray.set_tooltip(match s.state {
            SystemState::Paused => "Flash STT, en pause",
            SystemState::Recording => "Flash STT t'écoute",
            _ => "Flash STT",
        });
    }

    fn on_tray(self: &Arc<Self>, e: TrayEvent) {
        match e {
            TrayEvent::Activate { token } => match token {
                Some(token) => self.app.activate(token),
                None => self.open_window(),
            },
            TrayEvent::Menu(id) => match id.as_str() {
                "open" => self.open_window(),
                "quit" => self.app.quit(),
                "pause" => {
                    if let Some(c) = self.ctl() {
                        c.toggle_pause();
                    }
                }
                other => {
                    if let (Some(id), Some(c)) = (other.strip_prefix("model:"), self.ctl()) {
                        if let Err(e) = c.set_model(id) {
                            log::warn!("{e}");
                        }
                    }
                }
            },
            _ => {}
        }
    }

    fn open_window(&self) {
        self.app.open();
        self.app.focus();
    }

    // ---- Horloge ----

    /// Fait écrire la voix toutes les 50 ms quand il y a une voix à montrer,
    /// et l'interface une fois par seconde.
    fn run_clock(self: Arc<Self>) {
        let mut second = Instant::now();
        let mut seconds = 0u64;
        let mut quiet = (0.0f32, 0.0f32);
        let mut settings = None;
        loop {
            let guiding = self.guiding.load(Ordering::Relaxed);
            if guiding {
                self.follow_settings(&mut settings);
            } else {
                settings = None;
            }
            let state = self.ctl().map_or(SystemState::Idle, |c| c.engine.state());
            let live = matches!(state, SystemState::Recording | SystemState::Session);
            if live {
                quiet.0 = take(&self.level, quiet.0);
                if self.wave.push(quiet.0) {
                    // Une boucle de plus : la page et la bande se redessinent.
                    self.app.update(|_, _| {});
                    self.hud.update(|_, _| {});
                }
            } else if quiet.0 > 0.0 || !self.wave.is_flat() {
                quiet.0 = 0.0;
                self.wave.rest();
            }
            let probing = self.probe_level.load(Ordering::Relaxed) != SILENT || quiet.1 > 0.001;
            if probing {
                quiet.1 = take(&self.probe_level, quiet.1);
                if self.probe.push(quiet.1) {
                    self.app.update_if(|s, _| {
                        s.on_voice();
                        s.welcome.is_some()
                    });
                }
            }
            if second.elapsed() >= Duration::from_secs(1) {
                second += Duration::from_secs(1);
                self.app.update_if(|s, _| s.tick());
                seconds = if state == SystemState::Session { seconds + 1 } else { 0 };
                if seconds > 0 {
                    self.pill.update(move |p, _| p.seconds = seconds);
                }
            }
            std::thread::park_timeout(Duration::from_millis(if live || probing { STEP_MS } else if guiding { 80 } else { 200 }));
        }
    }
}

/// Garde la mesure la plus forte entre deux pas de l'onde.
fn louder(slot: &AtomicU32, v: f32) {
    let _ = slot.try_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
        (old == SILENT || f32::from_bits(old) < v).then_some(v.to_bits())
    });
}

/// Prend la mesure ; si le micro livre par gros blocs, la précédente décroît.
fn take(slot: &AtomicU32, last: f32) -> f32 {
    match slot.swap(SILENT, Ordering::Relaxed) {
        SILENT => last * 0.7,
        bits => f32::from_bits(bits),
    }
}

impl Host for Arc<Desktop> {
    fn apply(&self, old: &Settings, new: &Settings) -> Result<(), String> {
        let keys = |s: &Settings| (s.hotkey.clone(), s.hotkey_pause.clone(), s.hotkey_session.clone(), s.hotkey_dictate.clone());
        if keys(old) != keys(new) {
            if let Err(e) = self.take_hotkeys(new) {
                let _ = self.take_hotkeys(old);
                return Err(e);
            }
        }
        self.place(new);
        Ok(())
    }

    fn pause_hotkeys(&self, paused: bool) {
        if paused {
            self.drop_hotkeys();
        } else if lock(&self.hotkeys).is_empty() {
            if let Some(c) = self.ctl() {
                let _ = self.take_hotkeys(&c.settings());
            }
        }
    }

    fn step_aside(&self) {
        self.app.hide();
    }

    fn autostart(&self) -> bool {
        rune::login_item::status_with(&login()).is_enabled()
    }

    fn set_autostart(&self, on: bool) -> Result<(), String> {
        let r = if on { rune::login_item::enable_with(&login()) } else { rune::login_item::disable_with(&login()) };
        let now = r.map_err(|e| format!("Démarrage automatique : {e}"))?;
        // Coupé un jour dans les réglages du système : lui seul peut le rendre.
        if on && now == LoginItemStatus::RequiresApproval {
            let _ = rune::login_item::open_settings();
            return Err("Active Flash STT dans la liste qui vient de s'ouvrir : le système l'avait coupé.".into());
        }
        Ok(())
    }

    fn guide(&self) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            if !crate::platform::can_type() {
                crate::platform::forget_old_grant();
            }
            crate::platform::open_typing_settings();
            me.guiding.store(true, Ordering::Relaxed);
            if let Some(t) = me.ticker.get() {
                t.unpark();
            }
        });
    }

    fn end_guide(&self) {
        self.stop_guide();
    }
}

fn login() -> LoginItemOptions {
    LoginItemOptions::new().arg(AUTOSTART)
}

fn tray_icon(st: SystemState) -> TrayIcon {
    let bytes: &[u8] = match st {
        SystemState::Paused => include_bytes!("../icons/tray-pause.png"),
        SystemState::Recording | SystemState::Session => include_bytes!("../icons/tray-rec.png"),
        _ => include_bytes!("../icons/tray-normal.png"),
    };
    let (w, h, px) = decode_png(bytes).unwrap_or((1, 1, vec![0; 4]));
    TrayIcon::rgba(w, h, px)
}

pub fn decode_png(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut d = png::Decoder::new(bytes);
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?;
    let mut px = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut px).ok()?;
    px.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgba => Some((info.width, info.height, px)),
        png::ColorType::GrayscaleAlpha => {
            Some((info.width, info.height, px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()))
        }
        _ => None,
    }
}

fn tray_menu(s: &Ui) -> Vec<TrayItem> {
    let action = |id: &str, label: &str| TrayItem::Action { id: id.into(), label: label.into(), enabled: true };
    let mut items = vec![
        action("open", "Ouvrir Flash STT"),
        TrayItem::Separator,
        action("pause", if s.state == SystemState::Paused { "Réactiver" } else { "Suspendre" }),
    ];
    let models: Vec<TrayItem> = s
        .catalog
        .iter()
        .filter(|m| m.installed)
        .map(|m| TrayItem::Check { id: format!("model:{}", m.info.id), label: m.info.name.clone(), enabled: true, checked: m.info.id == s.s.model_name })
        .collect();
    if !models.is_empty() {
        items.push(TrayItem::Submenu { label: "Modèle".into(), enabled: true, items: models });
    }
    items.extend([TrayItem::Separator, action("quit", "Quitter")]);
    items
}

fn on_key(_: &mut Ui, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Command('w') => tx.close_window(),
        Key::Command('q') if cfg!(target_os = "macos") => tx.quit(),
        _ => return false,
    }
    true
}

fn init() -> Ui {
    Ui::new(Settings::default())
}

pub fn run() {
    let headless = rune::is_headless();
    rune::set_app_id(APP_ID);
    if !headless && !(crate::platform::first_instance(APP_ID) && rune::single_instance(APP_ID)) {
        return;
    }
    if headless && std::env::args().any(|a| a == "bande") {
        return overlay::board::run();
    }
    let (wave, probe) = (Wave::default(), Wave::default());
    let shared = (wave.clone(), probe.clone());
    let app = App::new(AppSpec::<Ui> {
        scenes: samples::SCENES,
        on_key: Some(on_key),
        fonts: theme::FONTS,
        families: ("Andika", if cfg!(windows) { "Consolas" } else { "Menlo" }),
        min_size: Some((680.0, 520.0)),
        ..AppSpec::new("Flash STT", (1040.0, 720.0), init, shell::view)
    })
    .init(move || {
        let mut s = init();
        (s.wave, s.probe) = shared;
        s
    })
    .allow_unmodified_shortcuts();
    #[cfg(target_os = "macos")]
    let app = app.titlebar(rune::Titlebar::new(44.0).traffic_lights(18.0, 16.0));
    if headless {
        app.run();
        return;
    }
    let mut app = app.keep_running().release_gpu_when_closed();

    let desktop = {
        let hud = app.overlay(OverlaySpec::new("flash-overlay", overlay::SIZE, overlay::hud).margin(20.0), Hud::new(wave.clone()));
        let pill = app.overlay(OverlaySpec::new("flash-session", overlay::PILL, overlay::pill).margin(20.0), Pill { seconds: 0, accent: "blue".into(), theme: "system".into(), look: theme::Style::default() });
        let mut spec = OverlaySpec::new("flash-guide", guide::SIZE, guide::view);
        spec.interactive = true;
        let guide = app.overlay(spec, Guide::new(crate::platform::app_to_drag()));
        let mark = app.overlay(OverlaySpec::new("flash-pointer", pointer::SIZE, pointer::pointer), Mark::new());
        let mut spec = OverlaySpec::new("flash-note", pointer::NOTE, pointer::note).margin(30.0);
        spec.edge = rune::ScreenEdge::Top;
        spec.align = rune::Align::End;
        let note = app.overlay(spec, Mark::new());
        Arc::new(Desktop {
            app: app.handle(),
            hud,
            pill,
            tray: Mutex::new(None),
            ctl: OnceLock::new(),
            hotkeys: Mutex::default(),
            escape: Mutex::default(),
            held: AtomicBool::new(false),
            notice: AtomicU64::new(0),
            level: AtomicU32::new(SILENT),
            probe_level: AtomicU32::new(SILENT),
            wave,
            probe,
            guide,
            pointer: mark,
            pointed: Mutex::default(),
            note,
            noted: AtomicU64::new(0),
            guiding: AtomicBool::new(false),
            ticker: OnceLock::new(),
        })
    };

    let emit: AppEmitter = {
        let d = Arc::clone(&desktop);
        Arc::new(move |e| d.on_event(e))
    };
    let ctl = match Controller::new(Paths::system(), emit) {
        Ok(c) => c,
        Err(e) => {
            // Dossier de données illisible : la fenêtre s'ouvre et le dit.
            desktop.app.update(move |s, _| s.say_bad(format!("Flash STT ne peut pas lire ses données : {e}")));
            app.run();
            return;
        }
    };
    let _ = desktop.ctl.set(Arc::clone(&ctl));
    let settings = ctl.settings();
    desktop.place(&settings);
    {
        let d = Arc::clone(&desktop);
        #[cfg(target_os = "macos")]
        {
            let pilot = Arc::clone(&ctl.pilot);
            ctl.engine.set_piloted(Arc::new(move || pilot.running() || pilot.hands.waiting()));
        }
        ctl.engine.set_escape_hook(Arc::new(move |on| d.capture_escape(on)));
    }
    {
        let d = Arc::clone(&desktop);
        let spec = TraySpec::new(APP_ID, "Flash STT", tray_icon(SystemState::Idle)).tooltip("Flash STT").menu(tray_menu(&init()));
        match Tray::new(spec, move |e| d.on_tray(e)) {
            Ok(t) => *lock(&desktop.tray) = Some(t),
            Err(e) => log::warn!("icône près de l'horloge indisponible : {e}"),
        }
    }
    {
        let (d, c) = (Arc::clone(&desktop), Arc::clone(&ctl));
        desktop.app.update(move |s, _| {
            s.can_type = crate::platform::can_type();
            s.attach(c, Arc::new(Arc::clone(&d)));
            let taken = d.take_hotkeys(&s.s);
            s.try_or_say(taken);
            d.refresh_tray(s);
        });
    }
    {
        let d = Arc::clone(&desktop);
        crate::platform::on_second_launch(APP_ID, move || d.open_window());
    }
    // Démarrage auto déjà actif : l'entrée est réécrite, au cas où l'app a
    // changé de place ou date d'avant l'argument.
    std::thread::spawn(|| {
        if rune::login_item::status_with(&login()).is_enabled() {
            if let Err(e) = rune::login_item::enable_with(&login()) {
                log::warn!("démarrage auto : {e}");
            }
        }
    });
    ctl.warm_start();

    let by_system = std::env::args().any(|a| a == AUTOSTART);
    let by_system = by_system && settings.start_minimized;
    // Sur Mac, l'app ne sait qu'une fois lancée qui l'a ouverte : la fenêtre
    // attend cette réponse, mais seulement si l'app démarre avec le Mac.
    #[cfg(target_os = "macos")]
    let by_system = by_system || settings.start_minimized && rune::login_item::status_with(&login()).is_enabled() && {
        let d = Arc::clone(&desktop);
        crate::platform::on_launch(move |by_login| {
            if !by_login {
                d.app.open();
                d.app.focus();
            }
        });
        true
    };
    let app = if by_system { app.windowless() } else { app };
    let clock = Arc::clone(&desktop);
    let ticker = std::thread::spawn(move || clock.run_clock());
    let _ = desktop.ticker.set(ticker.thread().clone());
    app.on_close_request(on_close).run();
    // Metal refuse qu'on sorte avec un modèle encore chargé (abandon brutal).
    #[cfg(target_os = "macos")]
    ctl.pilot.shut_down();
    ctl.engine.shut_down();
}

/// Fermer la fenêtre garde l'app près de l'horloge, sauf réglage contraire.
fn on_close(s: &mut Ui, tx: &mut Tx) -> CloseResponse {
    s.leave_mic_test();
    if s.ctl.as_ref().is_some_and(|c| c.engine.rehearsing()) {
        s.end_rehearsal();
    }
    s.end_capture();
    if !s.s.close_to_tray {
        tx.quit();
    }
    CloseResponse::Close
}
