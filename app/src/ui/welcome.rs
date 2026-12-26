//! Premier lancement : la première page du cahier. Une seule chose compte,
//! arriver à une première phrase dictée. Rien n'est expliqué qui puisse être
//! fait : chaque ligne est un geste, vérifié pour de vrai, puis coché en
//! rouge dans la marge. Le téléchargement est la seule attente, alors le
//! reste se règle pendant qu'il avance.
//!
//! La première question est l'apparence, et la suite la porte. Le cahier se
//! remplit ligne après ligne ; ailleurs, les étapes tiennent dans la
//! navigation (`rail`) et ta voix s'écrit dans un champ (`field`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{Current, El, KeyEvent, LiveRegion, Shape, Transition, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, Progress};

use super::kit::{Choice, Look, button, glyph, group, ink_button, megabytes, pad, panel, select};
use super::stage::{Line, Wave, ruling, write};
use super::theme;
use super::{Download, Hotkey, MACHINE, Page, Ui, dates, icons, looks};
use crate::controller::{Controller, Lesson};
use crate::models::SUGGESTED;
use crate::settings::RecordMode;
use crate::state::SystemState;

const YOURS: &str = if cfg!(target_os = "macos") { "ton Mac" } else { "ton PC" };

/// Boucles écrites avant de croire qu'une voix, pas un clic, a parlé.
const VOICED: usize = 3;
/// Sans un son au bout de ce temps, on propose un autre micro.
const DEAF: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum Step {
    Look,
    Model,
    Mic,
    Key,
    Type,
    Say,
    Order,
    Start,
    End,
}

/// Ce que la personne a déjà fait. L'étape s'en déduit, elle n'est pas
/// enregistrée : on ne peut pas être « à l'étape 4 » sans micro.
#[derive(Clone, Debug, Default)]
pub struct Welcome {
    /// L'apparence a été choisie, même si c'est celle de départ.
    pub looked: bool,
    pub begun: bool,
    /// La liste des modèles est ouverte.
    pub choosing: bool,
    pub listening: Option<Instant>,
    pub voiced: bool,
    pub heard: bool,
    pub presses: u8,
    /// Le raccourci n'a pas été essayé.
    pub no_key: bool,
    /// La demande de macOS a été montrée.
    pub asked: bool,
    pub later: bool,
    pub said: Option<String>,
    /// Dernière dictée sans un mot.
    pub mute: bool,
    pub kept: bool,
    /// Ce qui a été compris à la place d'un ordre.
    pub misheard: Option<String>,
    pub opened: Option<String>,
    pub no_order: bool,
    /// La question du démarrage a eu sa réponse.
    pub started: bool,
}

const DOES: &str = if cfg!(target_os = "macos") { "Tu dis ce que tu veux, Flash STT le fait dans tes apps." } else { "Flash STT écoute ta voix et l'écrit dans l'app où tu travailles." };

impl Ui {
    pub fn step(&self) -> Option<Step> {
        let w = self.welcome.as_ref()?;
        let coming = self.arriving().is_some();
        Some(if !w.looked {
            Step::Look
        } else if !(self.model_ready() && w.begun || coming) {
            Step::Model
        } else if !w.heard {
            Step::Mic
        } else if w.presses < 2 && !w.no_key {
            Step::Key
        } else if !self.can_type && !w.later {
            Step::Type
        } else if !w.kept && !(cfg!(target_os = "macos") && self.model_ready()) {
            // Sur Mac, on n'y apprend pas à dicter : on y attend le modèle.
            Step::Say
        } else if w.opened.is_none() && !w.no_order && self.s.voice_commands {
            Step::Order
        } else if !self.autostart && !w.started {
            Step::Start
        } else {
            Step::End
        })
    }

    /// Le modèle en route.
    fn arriving(&self) -> Option<(&String, &Download)> {
        self.downloads.iter().find(|(id, _)| crate::models::writes_voice(id))
    }

    /// Dit au raccourci ce qu'il doit faire à cette étape.
    pub fn teach(&self) {
        let Some(c) = &self.ctl else { return };
        // Une dictée finit comme elle a commencé.
        if matches!(c.engine.state(), SystemState::Recording | SystemState::Transcribing) {
            return;
        }
        c.set_lesson(self.lesson(crate::platform::in_front()));
    }

    /// L'introduction n'a la main que si on la regarde. Fermée ou derrière une
    /// autre app, le raccourci dicte pour de vrai.
    pub fn lesson(&self, in_front: bool) -> Lesson {
        match self.step() {
            None | Some(Step::Start | Step::End) => Lesson::None,
            Some(_) if !in_front => Lesson::None,
            Some(Step::Say | Step::Order) if self.model_ready() => Lesson::Rehearse,
            Some(_) => Lesson::Press,
        }
    }

    fn learn(&mut self, f: impl FnOnce(&mut Welcome)) {
        let before = self.step();
        if let Some(w) = &mut self.welcome {
            f(w);
        }
        if self.step() != before {
            self.end_rehearsal();
        }
        self.teach();
    }

    /// On quitte l'essai : le micro se ferme avec lui.
    pub fn end_rehearsal(&self) {
        if let Some(c) = &self.ctl {
            if self.welcome.is_some() && c.engine.state() == SystemState::Recording {
                c.cancel_recording();
            }
        }
    }

    pub fn open_welcome(&mut self) {
        self.go(Page::Home);
        self.welcome = Some(Welcome::default());
        self.teach();
    }

    fn close_welcome(&mut self) {
        self.leave_mic_test();
        self.end_rehearsal();
        self.end_capture();
        if let Some(h) = &self.host {
            h.end_guide();
        }
        self.welcome = None;
        self.select = None;
        self.save(|s| s.welcomed = true);
        self.teach();
        self.go(Page::Home);
    }

    /// Le raccourci a été pressé pendant la leçon. Faux si ce n'est pas encore
    /// le moment.
    pub fn pressed(&mut self) -> bool {
        if self.step() != Some(Step::Key) {
            return false;
        }
        // Seul le mode manuel demande un second appui.
        let n = if self.s.record_mode == RecordMode::Manual { 1 } else { 2 };
        self.learn(|w| w.presses += n);
        let done = self.step() != Some(Step::Key);
        crate::sounds::play(if done { crate::sounds::SoundKind::Stop } else { crate::sounds::SoundKind::Start });
        true
    }

    fn listen(&mut self) {
        self.leave_mic_test();
        self.probing = true;
        self.learn(|w| w.listening = Some(Instant::now()));
        self.open_ear();
    }

    /// Hors du fil de l'interface : macOS peut retenir l'ouverture du micro
    /// tant que la personne n'a pas répondu à sa question.
    fn open_ear(&self) {
        let Some(c) = self.ctl.clone() else { return };
        std::thread::spawn(move || {
            c.stop_probe();
            if let Err(e) = c.start_probe() {
                c.report(e);
            }
        });
    }

    /// Le stylo vient d'écrire une boucle de plus.
    pub fn on_voice(&mut self) {
        if self.step() == Some(Step::Mic) && self.probe.voiced() >= VOICED {
            self.learn(|w| w.voiced = true);
        }
    }

    pub fn on_said(&mut self, said: &str) {
        let said = said.trim().to_string();
        let step = self.step();
        self.learn(|w| match step {
            Some(Step::Say) => {
                w.mute = said.is_empty();
                if !w.mute {
                    w.said = Some(said);
                }
            }
            Some(Step::Order) if !said.is_empty() => w.misheard = Some(said),
            _ => {}
        });
    }

    pub fn on_opened(&mut self, app: &str) {
        let app = app.to_string();
        self.learn(|w| {
            w.kept = true;
            w.opened = Some(app);
        });
    }

    /// Une fois par seconde. Vrai s'il faut redessiner.
    pub fn tick_welcome(&mut self) -> bool {
        let Some(w) = self.welcome.clone() else { return false };
        self.teach();
        if self.step() != Some(Step::Mic) {
            return false;
        }
        if w.voiced {
            // Un battement, le temps de voir sa voix sur la page.
            self.leave_mic_test();
            self.learn(|w| w.heard = true);
            return true;
        }
        let Some(since) = w.listening else { return false };
        let secs = since.elapsed().as_secs();
        // Accord donné après l'ouverture : certains micros restent muets
        // jusqu'à ce qu'on les rouvre.
        if self.probing && secs > 0 && secs.is_multiple_of(4) && self.probe.is_flat_line() {
            self.open_ear();
        }
        if since.elapsed() > DEAF && self.devices.is_empty() && self.ctl.is_some() {
            self.devices = Controller::microphones();
        }
        true
    }

    /// Un modèle conseillé déjà sur la machine. Pas n'importe lequel :
    /// certains ne comprennent que l'anglais.
    fn at_hand(&self) -> Option<String> {
        SUGGESTED.iter().find(|id| self.catalog.iter().any(|m| m.installed && m.info.id == **id)).map(ToString::to_string)
    }

    fn begin(&mut self) {
        if !self.model_ready() {
            // Un modèle déjà sur la machine évite le téléchargement.
            if let Some(id) = self.at_hand() {
                if let Some(c) = self.ctl.clone() {
                    let r = c.set_model(&id);
                    if self.try_or_say(r).is_none() {
                        return;
                    }
                }
            } else if let Some(m) = self.catalog.iter().find(|m| m.info.id == SUGGESTED[0]).map(|m| m.info.clone()) {
                self.download(m.repo, m.id);
            }
        }
        self.learn(|w| w.begun = true);
    }
}

/// Une ligne déjà écrite : cochée, ou ce qui la remplace dans la marge.
struct Written {
    key: &'static str,
    words: String,
    mark: Mark,
}
enum Mark {
    Tick,
    Percent(f32),
    Skipped,
}

fn written(s: &Ui, w: &Welcome, now: Step) -> Vec<Written> {
    let mut out = Vec::new();
    let mut add = |key, words: String, mark| out.push(Written { key, words, mark });
    let past = |step: Step| (step as u8) < now as u8;
    if past(Step::Look) {
        add("look", format!("Tu as choisi {}.", theme::style().name()), Mark::Tick);
    }
    if past(Step::Model) {
        match s.arriving() {
            Some((id, d)) => add("model", format!("{} {}.", s.model_name(id), if d.paused { "est en pause" } else { "arrive" }), Mark::Percent(share(d))),
            None => add("model", format!("{} te comprend.", s.model_name(&s.s.model_name)), Mark::Tick),
        }
    }
    if past(Step::Mic) {
        add("mic", "Je t'entends bien.".into(), Mark::Tick);
    }
    if past(Step::Key) {
        add("key", format!("{} pour parler.", keys(&s.s.hotkey, " et ")), if w.no_key { Mark::Skipped } else { Mark::Tick });
    }
    if past(Step::Type) && cfg!(target_os = "macos") {
        let (words, mark) = if s.can_type { ("Je clique et j'écris pour toi.", Mark::Tick) } else { ("J'ouvre des apps, sans cliquer dedans.", Mark::Skipped) };
        add("type", words.into(), mark);
    }
    if past(Step::Say) {
        if let Some(said) = &w.said {
            add("say", said.clone(), Mark::Tick);
        }
    }
    if past(Step::Order) {
        if let Some(app) = &w.opened {
            add("order", format!("Tu as ouvert {app}."), Mark::Tick);
        }
    }
    if past(Step::Start) {
        let (words, mark) = if s.autostart { (format!("Je démarre avec {YOURS}."), Mark::Tick) } else { ("Tu m'ouvres toi-même.".into(), Mark::Skipped) };
        add("start", words, mark);
    }
    out
}

fn share(d: &Download) -> f32 {
    if d.total > 0 { (d.done as f32 / d.total as f32).clamp(0.0, 1.0) } else { 0.0 }
}

fn keys(combo: &str, with: &str) -> String {
    combo.split('+').map(super::kit::key_name).collect::<Vec<_>>().join(with)
}

/// La calculatrice est sur toutes les machines, et l'ouvrir ne dérange rien.
const ORDER: &str = "Ouvre la calculatrice";

/// Un interligne du cahier.
fn unit(l: &Look) -> f32 {
    if l.width < 640.0 { 12.0 } else { 15.0 }
}

/// Le nom des étapes, pour la navigation : ce qui reste à faire se voit.
fn steps(s: &Ui) -> Vec<(Step, &'static str, &'static str)> {
    let mut all = vec![(Step::Look, "look", "Apparence"), (Step::Model, "model", "Modèle"), (Step::Mic, "mic", "Micro"), (Step::Key, "key", "Raccourci")];
    if cfg!(target_os = "macos") {
        all.push((Step::Type, "type", "Autorisation"));
    }
    if !cfg!(target_os = "macos") {
        all.push((Step::Say, "say", "Première phrase"));
    } else if !s.model_ready() {
        all.push((Step::Say, "say", "Téléchargement"));
    }
    if s.s.voice_commands {
        all.push((Step::Order, "order", "Premier ordre"));
    }
    all.push((Step::Start, "start", "Démarrage"));
    all
}

/// `nav` : largeur de la marge. Les trois apparences partagent la même
/// colonne, à la même place : changer d'apparence ne déplace rien sous le
/// pointeur et garde le focus.
pub fn view(s: &Ui, l: &Look, nav: f32, height: f32, layer: &mut Vec<El>) -> El {
    let (Some(w), Some(now)) = (&s.welcome, s.step()) else { return el() };
    let t = &l.t;
    let x = nav + pad(l);
    let skip = row()
        .key("skip-row")
        .pin(None, Some(12.0), Some(pad(l) - 12.0 + t.gutter), None)
        .children((now != Step::End).then(|| button(&l.k, "skip", "Passer l'introduction", ButtonVariant::GhostMuted, |s, _| s.close_welcome())));
    let head = if t.ruled() { sheet(s, l, w, now, nav, height) } else { el().key("sheet").w_full().h(clear(l, now, height)).window_drag() };
    let (about, act) = below(s, w, now, l, layer);
    let about = text(about).key("about").live_region(LiveRegion::Polite).font(theme::body()).color(t.ink).wrap().max_w(560.0).min_h(theme::body().line_px() * 2.0);
    let intro = if t.ruled() {
        about
    } else {
        // Hors du cahier, la voix et la phrase n'ont pas de ligne où se
        // poser : la phrase est un titre.
        let voice = (now == Step::Model).then(|| row().key("voice").w(l.width - pad(l) * 2.0).child(sample(l, 13.0)));
        let title = text(words(s, w, now)).key("words").role("heading").level(1).w_full().font(theme::hand(30.0, HEAD)).color(t.ink).wrap();
        col().key("intro").w_full().gap(10.0).children(voice).child(title).child(about)
    };
    el().key("welcome")
        .w_full()
        .h_full()
        .children((t.gutter > 0.0).then(|| {
            el().key("panel").absolute(nav, t.gutter).size(l.width, height - t.gutter * 2.0).fill(t.page).radius(t.radius + 2.0).border(t.edge, t.line)
        }))
        .child(
            col().key("scroll").w_full().h_full().scroll(rune::ScrollSpec::default()).child(head.child(skip)).child(
                col()
                    .key(format!("{now:?}"))
                    .w_full()
                    .pl(x)
                    .pr(pad(l) + t.gutter)
                    .pt(if t.ruled() { 20.0 } else { 0.0 })
                    .pb(28.0)
                    .gap(20.0)
                    .child(intro)
                    .children((!t.ruled()).then(|| field(s, w, now, l)).flatten())
                    .children(act),
            ),
        )
        .children((!t.ruled()).then(|| rail(s, l, w, now, nav, height)))
}

/// Hauteur de ligne du titre hors du cahier.
const HEAD: f32 = 36.0;

/// Le blanc au-dessus du titre, hors du cahier. À l'étape de l'apparence, il
/// met les aperçus exactement où le cahier les met.
fn clear(l: &Look, now: Step, height: f32) -> f32 {
    let u = unit(l);
    let same = u * 8.0 + (theme::X_HEIGHT.recip() * 0.4715 * u) * 0.5 + 20.0 - HEAD - 10.0;
    if now == Step::Look { same } else { (height * 0.2).clamp(same, 180.0) }
}

/// La page du cahier, qui se remplit ligne après ligne.
fn sheet(s: &Ui, l: &Look, w: &Welcome, now: Step, nav: f32, height: f32) -> El {
    let t = &l.t;
    let u = unit(l);
    let line = u * 4.0;
    let font = theme::hand(u / theme::X_HEIGHT, line);
    let base = theme::baseline(&font);
    let x = nav + pad(l);
    let inner = l.width - pad(l) * 2.0;

    // Dès qu'on parle pour de bon, une page neuve : la phrase et les boutons
    // gardent leur place jusqu'à la fin.
    let fresh = now >= Step::Say;
    let mut done = if fresh { Vec::new() } else { written(s, w, now) };
    // La page défile comme un cahier : les plus vieilles lignes sortent par
    // le haut quand la fenêtre est petite.
    let live = match (now, &w.said) {
        (Step::Model, _) => 2,
        // Sa première phrase, en entier.
        (Step::Say, Some(t)) if s.state == SystemState::Idle => {
            let fits = (inner / (font.size * 0.5)).max(1.0) as usize;
            (t.chars().count() / fits + 1).clamp(2, 4)
        }
        _ if fresh => 2,
        _ => 1,
    };
    let room = ((height - if w.choosing { 460.0 } else { 250.0 }) / line) as usize;
    let extra = (done.len() + live + 1).saturating_sub(room.max(live + 1));
    done.drain(..extra.min(done.len()));

    let day = theme::hand(u * 1.35, line);
    let mut sheet = el()
        .key("sheet")
        .w_full()
        .h(line * (done.len() + live + 1) as f32 + (base - line / 2.0) * 0.5)
        .window_drag()
        .child(ruling(*t, u, base, true))
        .child(row().key("day").absolute(x, base - theme::baseline(&day)).child(text(dates::date(&s.today)).font(day).color(t.muted)));
    for (i, d) in done.iter().enumerate() {
        let y = line * (i + 1) as f32;
        let mark = match d.mark {
            Mark::Tick => tick(t.margin, u).key("tick").transition(Transition::scale(0.4)),
            Mark::Percent(f) => percent(l, f),
            Mark::Skipped => el().key("dash").size(u, 2.0).fill(t.muted),
        };
        sheet = sheet
            .child(row().key(format!("mark-{}", d.key)).absolute(0.0, y + base - u * 2.0).w(nav - 14.0).h(u * 2.0).justify_end().center_y().child(mark))
            .child(row().key(d.key).absolute(x, y).w(inner).child(text(d.words.clone()).key("words").font(font).color(t.muted).max_lines(1).truncate()));
        if let Mark::Percent(f) = d.mark {
            // L'attente est une ligne qu'on repasse à l'encre.
            sheet = sheet.child(el().key("ink").absolute(x, y + base - 1.0).size((inner * f).max(2.0), 3.0).radius(1.5).fill(t.accent));
        }
    }
    let y = line * (done.len() + 1) as f32;
    sheet.child(col().key("now").absolute(x, y).w(inner).h(line * live as f32).child(current(s, w, now, l, u, live)))
}

fn percent(l: &Look, f: f32) -> El {
    text(format!("{:.0} %", f * 100.0)).key("percent").font(theme::strong().features("'tnum' 1")).color(l.t.accent)
}

/// Hors du cahier : les étapes, à la place et avec le dessin de la future
/// navigation. Faites, elles disent leur résultat ; en fenêtre étroite il
/// n'en reste que les marques.
fn rail(s: &Ui, l: &Look, w: &Welcome, now: Step, nav: f32, height: f32) -> El {
    let t = &l.t;
    // Fenêtre basse : une ligne par étape, pour qu'elles se voient toutes.
    let most = if height < 640.0 { 1 } else { 3 };
    let slim = nav < 120.0;
    let done = written(s, w, now);
    let item = |(i, (step, key, name)): (usize, (Step, &'static str, &'static str))| {
        let d = done.iter().find(|d| d.key == key);
        let past = (step as u8) < now as u8;
        let on = step == now;
        let color = if on || past { t.ink } else { t.muted };
        let mark = match d.map(|d| &d.mark) {
            Some(Mark::Tick) => glyph(&icons::CHECK, 19.0, t.accent).key("tick").transition(Transition::scale(0.4)),
            Some(Mark::Percent(f)) if slim => percent(l, *f),
            Some(Mark::Percent(_)) => glyph(&icons::DOWNLOAD, 19.0, t.accent),
            Some(Mark::Skipped) => el().key("dash").size(10.0, t.edge.max(1.5)).fill(t.muted),
            None if past => el().key("dash").size(10.0, t.edge.max(1.5)).fill(t.muted),
            None => text((i + 1).to_string()).key("n").font(if on { theme::strong() } else { theme::label() }.features("'tnum' 1")).color(if on { t.accent } else { t.muted }),
        };
        let told = d.map_or_else(|| name.to_string(), |d| d.words.clone());
        let state = match d.map(|d| &d.mark) {
            Some(Mark::Tick) => "fait",
            Some(Mark::Percent(_)) => "en cours",
            _ if on => "étape en cours",
            _ if past => "passé",
            _ => "à venir",
        };
        let share = d.and_then(|d| if let Mark::Percent(f) = d.mark { Some(f) } else { None });
        let mut r = row().key(key).role("listitem").label(format!("{told} ({state})")).w_full().min_h(36.0).py(7.0).gap(11.0).radius(t.round);
        r = if slim { r.center() } else { r.px(11.0) }.help(if slim || most == 1 && d.is_some() { told.as_str() } else { "" });
        if on {
            r = r.current(Current::Step).fill(t.picked());
        }
        r.child(if slim { mark } else { row().key("mark").w(19.0).h(theme::label().line_px()).center().child(mark) }).children((!slim).then(|| {
            col()
                .key("told")
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(text(told).key("words").font(if on { theme::strong() } else { theme::label() }).color(color).wrap().max_lines(most))
                .children(share.map(|f| {
                    row()
                        .key("share")
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(col().key("bar").grow(1.0).child(Progress::new(Some(f)).height(4.0).color(t.accent).build(&l.k)))
                        .child(text(format!("{:.0} %", f * 100.0)).key("percent").font(theme::number()).color(t.muted))
                }))
        }))
    };
    col()
        .key("rail")
        .absolute(0.0, 0.0)
        .w(nav)
        .h_full()
        .px(12.0)
        .pt(if cfg!(target_os = "macos") { 44.0 } else { 16.0 })
        .pb(12.0)
        .fill(t.rail)
        .window_drag()
        .children((!slim).then(|| row().key("brand").h(44.0).px(11.0).mb(6.0).center_y().child(text("Flash STT").key("name").font(theme::strong()).color(t.ink))))
        .child(
            col()
                .key("steps")
                .role("list")
                .label("Étapes")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(2.0)
                .scroll(rune::ScrollSpec::default())
                .children(steps(s).into_iter().enumerate().map(item)),
        )
        .children((!slim).then(|| super::shell::signature(l, nav)).flatten())
        .children((t.gutter == 0.0).then(|| el().key("margin").absolute(nav - t.edge, 0.0).w(t.edge).h_full().fill(t.line)))
}

/// Hors du cahier : le champ où ta voix, puis tes mots, s'écrivent. Il est là
/// avant que tu parles, comme celui de l'app où tu dicteras.
fn field(s: &Ui, w: &Welcome, now: Step, l: &Look) -> Option<El> {
    const U: f32 = 10.0;
    let t = &l.t;
    let outer = (l.width - pad(l) * 2.0).min(640.0);
    let line = |state, preview, wave, lines| {
        write(&Line { state, preview, wave, width: outer - (t.inset + t.edge) * 2.0, unit: U, lines, t: *t, meter_bar: false })
    };
    let lines = if now == Step::Say { 2 } else { 1 };
    let speaking = matches!(s.state, SystemState::Recording | SystemState::Transcribing);
    let inside = match (now, &w.said) {
        (Step::Mic, _) if w.listening.is_some() => line(SystemState::Recording, "", &s.probe, 1),
        (Step::Say, None) if !s.model_ready() => {
            let (_, d) = s.arriving()?;
            let bar = Progress::new(Some(share(d))).height(6.0).color(if d.paused { t.muted } else { t.accent }).build(&l.k);
            return Some(col().key("wait").label("Téléchargement du modèle").w_full().max_w(560.0).child(bar));
        }
        (Step::Say | Step::Order, _) if speaking => line(s.state, &s.preview, &s.wave, lines),
        (Step::Say, Some(said)) => col().w_full().min_h(U * 8.0).py(5.0).child(text(said.clone()).key("said").w_full().font(theme::hand(U / theme::X_HEIGHT, 30.0)).color(t.ink).wrap()),
        (Step::Say | Step::Order, _) => line(SystemState::Idle, "", &s.wave, lines),
        _ => return None,
    };
    Some(panel(l).key("field").w(outer).px(t.inset).py(8.0).child(inside.key("inside")))
}

/// Une voix qui se dessine, dans l'écriture de l'apparence.
fn sample(l: &Look, u: f32) -> El {
    write(&Line { state: SystemState::Recording, preview: "", wave: &Wave::sample(15), width: l.width - pad(l) * 2.0, unit: u, lines: 1, t: l.t, meter_bar: false })
}

/// Le trait rouge de la marge, par-dessus la réglure.
pub fn margin(l: &Look, nav: f32) -> El {
    el().key("margin").a11y_hidden().absolute(nav - 1.0, 0.0).w(2.0).h_full().fill(l.t.margin)
}

/// La coche du maître, d'un seul geste.
fn tick(color: rune::Color, u: f32) -> El {
    let pts = vec![[0.0, u * 0.85], [u * 0.18, u * 0.98], [u * 0.5, u * 1.5], [u * 0.62, u * 1.42], [u * 0.95, u * 0.62], [u * 1.6, 0.0]];
    el().a11y_hidden().size(u * 1.6, u * 1.6).shape(Shape::new().stroke(pts, (u * 0.17).max(2.0), color))
}

/// La ligne qu'on est en train d'écrire dans le cahier.
fn current(s: &Ui, w: &Welcome, now: Step, l: &Look, u: f32, lines: usize) -> El {
    let speaking = matches!(s.state, SystemState::Recording | SystemState::Transcribing);
    let line = |state, preview, wave| {
        write(&Line { state, preview, wave, width: l.width - pad(l) * 2.0, unit: u, lines, t: l.t, meter_bar: false })
    };
    let words = words(s, w, now);
    if now == Step::Mic && w.listening.is_some() {
        return line(SystemState::Recording, &words, &s.probe);
    }
    if speaking && matches!(now, Step::Say | Step::Order) {
        return line(s.state, &s.preview, &s.wave);
    }
    if now == Step::Model {
        // La promesse, montrée : une voix, puis ses mots.
        return col().w_full().child(sample(l, u).key("voice")).child(headline(&words, l, u, 1));
    }
    // Sa phrase prend la place de la consigne.
    match &w.said {
        Some(said) if now == Step::Say && s.model_ready() => headline(said, l, u, lines),
        _ => headline(&words, l, u, lines),
    }
}

/// La consigne, la même dans les trois apparences.
fn words(s: &Ui, w: &Welcome, now: Step) -> String {
    match now {
        Step::Look => "Choisis ton apparence.".into(),
        Step::Model => if cfg!(target_os = "macos") { "Parle, ton Mac le fait." } else { "Parle, et ça s'écrit." }.into(),
        Step::Mic if w.voiced => "Je t'entends.".into(),
        Step::Mic if w.listening.is_some() => "Dis bonjour.".into(),
        Step::Mic => "D'abord, il faut que je t'entende.".into(),
        Step::Key if w.presses > 0 => "Là, je t'écoute.".into(),
        Step::Key => format!("Appuie sur {}.", keys(&s.s.hotkey, " + ")),
        Step::Type => "Laisse-moi agir à ta place.".into(),
        Step::Say if !s.model_ready() => "Encore un instant.".into(),
        Step::Say => "Dis ta première phrase.".into(),
        Step::Order => format!("Dis « {ORDER} »."),
        Step::Start => format!("Je démarre avec {YOURS} ?"),
        Step::End => "C'est à toi.".into(),
    }
}

fn headline(words: &str, l: &Look, u: f32, lines: usize) -> El {
    let t = text(words.to_string())
        .key("words")
        .role("heading")
        .level(1)
        .w_full()
        .font(theme::hand(u / theme::X_HEIGHT, u * 4.0))
        .color(l.t.ink);
    if lines == 1 { t.max_lines(1).truncate() } else { t.wrap().max_lines(lines) }
}

/// Une étape remplace l'autre d'un coup : fondues ou glissées, leurs phrases
/// se lisent l'une sur l'autre.
fn still(f: impl Fn(&mut Ui, &mut Tx) + 'static) -> impl Fn(&mut Ui, &mut Tx) + 'static {
    move |s, tx| {
        tx.instant();
        f(s, tx);
    }
}

/// Le geste de l'étape, atteignable au clavier.
fn primary(l: &Look, label: &str, f: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    ink_button(l, "go", label, still(f)).focusable(true)
}

/// Le raccourci, grandeur nature : c'est lui le geste de l'étape. Il s'allume
/// pendant qu'on parle.
fn caps(l: &Look, combo: &str, lit: bool) -> El {
    let t = &l.t;
    let (fill, ink, edge) = if lit { (t.accent, t.on_accent, t.accent) } else { (t.surface, t.ink, t.line) };
    row().key("caps").label(keys(combo, " + ")).gap(6.0).pr(8.0).center_y().children(combo.split('+').enumerate().map(|(i, k)| {
        row()
            .key(i.to_string())
            .a11y_hidden()
            .h(34.0)
            .min_w(34.0)
            .px(11.0)
            .center()
            .radius(t.round)
            .fill(fill)
            .border(t.edge, edge)
            .shadow(2.0, 0.0, edge)
            .child(text(super::kit::key_name(k)).key("t").font(theme::strong()).color(ink))
    }))
}

/// Sous la page : une phrase, puis le geste.
fn below(s: &Ui, w: &Welcome, now: Step, l: &Look, layer: &mut Vec<El>) -> (String, Vec<El>) {
    let quiet = |key: &'static str, label: &str, f: fn(&mut Ui, &mut Tx)| button(&l.k, key, label, ButtonVariant::GhostMuted, still(f));
    let acts = |all: Vec<El>| row().key("acts").gap(12.0).center_y().flex_wrap().children(all);
    let caps = || caps(l, &s.s.hotkey, w.presses == 1 && now == Step::Key || s.state == SystemState::Recording);
    // Le même geste à la souris, avec les mots de la page Dictée.
    let mouse = || {
        let name = if s.state == SystemState::Recording { if cfg!(target_os = "macos") { "J'ai fini" } else { "Écrire" } } else if cfg!(target_os = "macos") { "Parler" } else { "Dicter" };
        button(&l.k, "mouse", name, ButtonVariant::Neutral, |s, _| {
            if let Some(c) = &s.ctl {
                // Un clic ici est un essai, même si la fenêtre vient d'arriver
                // devant.
                if c.engine.state() == SystemState::Idle {
                    c.set_lesson(s.lesson(true));
                }
                c.toggle_recording();
            }
        })
    };
    let later = || {
        quiet("later", "Plus tard", |s, _| {
            if let Some(h) = &s.host {
                h.end_guide();
            }
            s.learn(|w| w.later = true);
        })
    };
    let again = if s.s.record_mode == RecordMode::Manual { ", parle, puis appuie encore" } else { " et parle" };
    match now {
        Step::Look => (
            "Toute l'app la prend. Tu pourras en changer dans les réglages.".into(),
            vec![
                looks::picker(s, l),
                row()
                    .key("acts")
                    .w(looks::width(l))
                    .gap(12.0)
                    .center_y()
                    .justify_between()
                    .child(primary(l, "Continuer", |s, _| s.learn(|w| w.looked = true)))
                    .child(looks::lighting(s, l)),
            ],
        ),
        Step::Model => {
            let here = s.model_ready() || s.at_hand().is_some();
            let size = s.catalog.iter().find(|m| m.info.id == SUGGESTED[0]).map_or(0, |m| m.info.size_mb);
            let about = if here {
                format!("{DOES} Tout se passe sur {MACHINE}, rien ne part sur internet.")
            } else {
                format!("{DOES} Il lui faut un modèle de {}, à télécharger une seule fois. Ensuite tout se passe sur {MACHINE}, rien ne part sur internet.", megabytes(size))
            };
            let name = if here { "Commencer" } else { "Télécharger et commencer" };
            let mut out = vec![acts(vec![
                primary(l, name, |s, _| s.begin()),
                quiet("choose", if w.choosing { "Cacher les autres modèles" } else { "Choisir un autre modèle" }, |s, _| s.learn(|w| w.choosing = !w.choosing)),
            ])];
            if w.choosing {
                let rows = SUGGESTED.iter().filter_map(|id| s.catalog.iter().find(|m| m.info.id == *id));
                out.push(group(l, "models", "", rows.map(|m| super::models::model(s, l, m).key(m.info.id.clone())).collect()));
            }
            (about, out)
        }
        Step::Mic if w.listening.is_none() => {
            let who = if cfg!(target_os = "macos") { "Ton Mac va te demander l'accès au micro. " } else { "" };
            (
                format!("{who}Flash STT n'écoute que quand tu le lui demandes."),
                vec![acts(vec![primary(l, "Ouvrir le micro", |s, _| s.listen())])],
            )
        }
        Step::Mic if !w.voiced && w.listening.is_some_and(|t| t.elapsed() > DEAF) => {
            let mut options = vec![(String::new(), "Celui du système".to_string())];
            options.extend(s.devices.iter().map(|d| (d.clone(), d.clone())));
            let device = select(&l.k, s, Choice { key: "device", label: "Micro", current: &s.s.audio_device, options, width: 240.0 }, layer, |s, id, _| {
                s.save(|x| x.audio_device = id.into());
                s.listen();
            });
            (
                "Je n'entends rien pour l'instant. Essaie un autre micro, ou vérifie que Flash STT a le droit de l'utiliser.".into(),
                vec![acts(vec![device, quiet("mic-settings", "Ouvrir les réglages du micro", |_, _| crate::platform::open_mic_settings())])],
            )
        }
        Step::Mic => ("Ta voix se dessine : plus tu parles fort, plus le trait monte.".into(), Vec::new()),
        Step::Key => {
            if s.capture == Some(Hotkey::Record) {
                let field = row()
                    .key("capture")
                    .label("Appuie sur le nouveau raccourci, Échap pour annuler")
                    .role("textbox")
                    .focusable(true)
                    .h(34.0)
                    .px(14.0)
                    .center()
                    .radius(l.t.round)
                    .border(1.5, l.t.accent)
                    .on_key_preview(|s: &mut Ui, ev: &KeyEvent, _: &mut Tx| {
                        s.capture_key(ev);
                        true
                    })
                    .child(text("Appuie sur les touches…").font(theme::label()).color(l.t.accent));
                return ("Choisis les touches qui te vont. Échap pour garder les anciennes.".into(), vec![field]);
            }
            let about = match (w.presses, s.s.record_mode) {
                (0, _) => "Ce raccourci marche partout, dans n'importe quelle app. Si rien ne se passe, une autre app l'utilise déjà : change-le.",
                _ => "Tu parlerais maintenant. Appuie encore une fois, comme quand tu as fini.",
            };
            let change = button(&l.k, "change", "Changer de raccourci", ButtonVariant::GhostMuted, |s, tx| {
                s.learn(|w| w.presses = 0);
                s.begin_capture(Hotkey::Record);
                tx.focus("capture", false);
            });
            (about.into(), vec![acts(vec![caps(), change, quiet("no-key", "Plus tard", |s, _| s.learn(|w| w.no_key = true))])])
        }
        Step::Type => (
            if w.asked && s.to_drag.is_some() {
                "Glisse Flash STT dans la liste Accessibilité, dans la fenêtre qui vient de s'ouvrir. La suite arrive toute seule dès que c'est fait.".into()
            } else if w.asked {
                "Active Flash STT dans la liste Accessibilité. La suite arrive toute seule dès que c'est fait.".into()
            } else {
                "Ton Mac veut ton accord avant qu'une app clique et écrive dans les autres. Sans lui, je peux seulement ouvrir des apps.".into()
            },
            vec![acts(match (&s.to_drag, w.asked) {
                (Some(app), true) => vec![super::guide::tile(&l.t, app).pr(16.0), quiet("again", "Rouvrir les réglages", |s, _| s.allow_typing()), later()],
                (None, true) => vec![primary(l, "Ouvrir les réglages", |_, _| crate::platform::open_typing_settings()), later()],
                _ => vec![
                    primary(l, "Autoriser", |s, _| {
                        s.allow_typing();
                        s.learn(|w| w.asked = true);
                    }),
                    later(),
                ],
            })],
        ),
        Step::Say if !s.model_ready() => match s.arriving() {
            Some((id, d)) if d.paused => {
                let (id, repo) = (id.clone(), d.repo.clone());
                ("Le téléchargement s'est arrêté. Il reprendra là où il en était.".into(), vec![acts(vec![primary(l, "Reprendre", move |s, _| s.download(repo.clone(), id.clone()))])])
            }
            Some((_, d)) if d.total > 0 => (format!("Il reste {}. Tout le reste est prêt, la suite démarre toute seule.", megabytes(d.total.saturating_sub(d.done) / 1_000_000)), Vec::new()),
            _ => ("La suite démarre toute seule.".into(), Vec::new()),
        },
        Step::Say if s.state == SystemState::Idle && w.said.is_some() => (
            "C'est toi qui l'as écrit. Dans tes apps, le texte arrive là où est ton curseur.".into(),
            vec![acts(vec![primary(l, "Continuer", |s, _| s.learn(|w| w.kept = true)), quiet("redo", "Recommencer", |s, _| s.learn(|w| w.said = None))])],
        ),
        Step::Say => (
            if s.state == SystemState::Recording {
                "Appuie encore quand tu as fini, ou tais-toi : ta phrase s'écrit.".into()
            } else if w.mute { format!("Je n'ai entendu aucun mot. Appuie{again}.") } else { format!("Ce que tu veux, une vraie phrase. Appuie{again}.") },
            vec![acts(vec![caps(), mouse()])],
        ),
        Step::Order => (
            match &w.misheard {
                Some(t) => format!("J'ai compris « {} ». Redis juste « {ORDER} ».", t.trim_end_matches('.')),
                None => format!("Je le fais, je n'écris rien. Appuie{}.", if s.s.record_mode == RecordMode::Manual { " et parle, elle s'ouvre dès que tu te tais" } else { " et parle" }),
            },
            vec![acts(vec![caps(), mouse(), quiet("no-order", "Continuer sans essayer", |s, _| s.learn(|w| w.no_order = true))])],
        ),
        Step::Start => {
            let tray = if cfg!(target_os = "macos") { "dans la barre des menus" } else { "près de l'horloge" };
            (
                format!("J'attends {tray}, sans ouvrir de fenêtre, et ton raccourci marche dès que tu ouvres ta session. Tu peux changer d'avis dans les réglages."),
                vec![acts(vec![
                    primary(l, "Oui, à chaque démarrage", |s, _| {
                        s.start_with_system();
                        s.learn(|w| w.started = true);
                    }),
                    quiet("no-start", "Non merci", |s, _| s.learn(|w| w.started = true)),
                ])],
            )
        }
        Step::End => {
            let tray = if cfg!(target_os = "macos") { "dans la barre des menus" } else { "près de l'horloge" };
            if cfg!(target_os = "macos") {
                return (
                    format!("Dans n'importe quelle app, appuie sur {} et dis ce que tu veux. Échap pour finir.", keys(&s.s.hotkey, " + ")),
                    vec![acts(vec![primary(l, "Commencer", |s, _| s.close_welcome())])],
                );
            }
            (
                format!("Dans n'importe quelle app, appuie sur {}{again}. Tu me retrouves {tray}.", keys(&s.s.hotkey, " + ")),
                vec![acts(vec![primary(l, "Commencer à dicter", |s, _| s.close_welcome())])],
            )
        }
    }
}

impl Ui {
    /// Premier lancement : ni introduction déjà vue, ni dictée passée.
    pub fn greet(&mut self, ctl: &Arc<Controller>) {
        if !self.s.welcomed && self.history.is_empty() {
            self.welcome = Some(Welcome::default());
        }
        ctl.set_lesson(Lesson::None);
        self.teach();
    }
}
