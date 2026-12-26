//! Bandes posées par-dessus les autres apps : la dictée et la session.
//! Elles ne prennent jamais le focus ni les clics.
//!
//! La bande dit trois choses, à trois places qui ne bougent pas : à gauche la
//! voix en direct (je t'entends), trois points (j'écris) ou un signe (c'est
//! fait) ; au milieu les mots ; à droite, au début, comment tout jeter. Elle
//! reste courte tant qu'il n'y a rien à lire.

use rune::{Align, Color, Cx, Cycle, El, LiveRegion, ScreenEdge, Spring, el, row, text};

use super::stage::{self, Line, Wave};
use super::theme::{self, Style, Theme};
use super::{icons, kit};
use crate::state::SystemState;

/// Avec la place de l'ombre autour.
pub const SIZE: (f32, f32) = (520.0, 88.0);
pub const PILL: (f32, f32) = (140.0, 60.0);
const EDGE: f32 = 18.0;
/// La bande quand il y a des mots à lire.
const FULL: f32 = SIZE.0 - EDGE * 2.0;

pub struct Hud {
    pub state: SystemState,
    pub preview: String,
    /// Message bref (« En pause ») à la place de la ligne.
    pub notice: Option<(String, String)>,
    /// Ce message se lit en entier, sur deux lignes : un problème, sauf `calm`.
    pub bad: bool,
    pub calm: bool,
    /// C'est fini : une coche, pas les points de ce qui se fait encore.
    pub done: bool,
    /// En conversation : Échap la finit au lieu de jeter une dictée.
    pub talk: bool,
    pub accent: String,
    /// Réglage « Thème ».
    pub theme: String,
    pub look: Style,
    pub meter_bar: bool,
    pub wave: Wave,
    /// Côté de l'écran où elle est posée : c'est de l'autre qu'elle s'allonge.
    pub align: Align,
}

impl Hud {
    pub fn new(wave: Wave) -> Self {
        Self {
            state: SystemState::Idle,
            preview: String::new(),
            notice: None,
            bad: false,
            calm: false,
            done: false,
            talk: false,
            accent: "blue".into(),
            theme: "system".into(),
            look: Style::default(),
            meter_bar: false,
            wave,
            align: Align::Center,
        }
    }
}

/// Les mesures de la bande dans chaque apparence.
struct Cut {
    h: f32,
    /// Un interligne.
    unit: f32,
    /// La case de gauche : la voix, ou la marge du cahier.
    cell: f32,
    /// Largeur sans mots à lire.
    short: f32,
}

fn cut() -> Cut {
    match theme::style() {
        Style::Net => Cut { h: 48.0, unit: 9.4, cell: 74.0, short: 316.0 },
        Style::Cahier => Cut { h: 56.0, unit: 10.0, cell: 64.0, short: 336.0 },
        Style::Contraste => Cut { h: 56.0, unit: 9.8, cell: 88.0, short: 372.0 },
    }
}

/// Une bande découpée dans la page ; l'ardoise, elle, a son cadre en bois. Le
/// fond est plein et le bord tranche avec lui : elle se lit sur tout.
fn strip(key: &'static str, h: f32, t: &Theme) -> El {
    let (r, edge, line) = match t.style {
        Style::Net => ((h / 3.0).round(), t.edge, t.ink.alpha(0.18)),
        Style::Contraste => (t.radius, t.edge, t.ink),
        Style::Cahier if t.dark => (7.0, 3.0, Color::srgb(0xA9825A)),
        Style::Cahier => (3.0, 1.0, t.line),
    };
    row().key(key).h(h).radius(r).fill(t.surface).border(edge, line).shadow(3.0, 14.0, Color::BLACK.alpha(0.3)).clip_rounded(r)
}

pub fn hud(s: &Hud, cx: &mut Cx<Hud>) -> El {
    theme::wear(s.look);
    let side = row().w_full().h_full().center_y().px(EDGE);
    let side = match s.align {
        Align::Start => side.justify_start(),
        Align::End => side.justify_end(),
        _ => side.justify_center(),
    };
    side.child(band(s, theme::is_dark(&s.theme, cx.system_dark())))
}

/// Trois points qui s'allument l'un après l'autre : la voix est finie, ça écrit.
fn dots(t: &Theme) -> El {
    const STOPS: &[(f32, f32)] = &[(0.0, 0.35), (0.2, 1.0), (0.5, 0.35), (1.0, 0.35)];
    row().a11y_hidden().gap(6.0).children((0..3u8).map(|i| {
        let beat = Cycle { period: 1.2, phase: f32::from(i) * 0.16, stops: STOPS, still: 1.0, fps: 20.0 };
        el().key(i.to_string()).size(6.0, 6.0).radius(3.0).fill(t.ink).cycle(beat)
    }))
}

/// Ce que dit la bande à qui ne la voit pas.
fn spoken(s: &Hud) -> String {
    match (&s.notice, s.state) {
        (Some((what, how)), _) => format!("{what}, {how}"),
        (None, SystemState::Recording) => "Flash STT t'écoute".into(),
        (None, SystemState::Transcribing) => "Flash STT écrit".into(),
        (None, _) => "Flash STT".into(),
    }
}

/// Dans Net, la bande est toujours sombre : un instrument, pas une page.
fn theme(dark: bool, accent: &str) -> Theme {
    Theme::new(dark || theme::style() == Style::Net, accent)
}

fn band(s: &Hud, dark: bool) -> El {
    let t = theme(dark, &s.accent);
    let c = cut();
    let font = theme::hand(c.unit / theme::X_HEIGHT, c.unit * 4.0);
    let top = (c.h - font.line_px()) / 2.0;
    let base = top + theme::baseline(&font);
    let listening = s.state == SystemState::Recording && s.notice.is_none();

    let mark = match (&s.notice, s.state) {
        (Some(_), _) if s.done => kit::glyph(&icons::CHECK, 22.0, t.accent).key("over"),
        (Some(_), _) if s.bad && s.calm => dots(&t).key("doing"),
        (Some(_), _) if s.bad => kit::glyph(&icons::ALERT, 22.0, t.margin).key("bad"),
        (Some(_), SystemState::Paused) => kit::glyph(&icons::PAUSE, 22.0, t.ink).key("paused"),
        (Some(_), _) => kit::glyph(&icons::CHECK, 22.0, t.ink).key("done"),
        (None, SystemState::Recording) if s.meter_bar => stage::meter(&s.wave, c.cell - 34.0, &t).key("meter"),
        (None, SystemState::Recording) if t.ruled() => stage::scribble(&s.wave, c.unit, t.accent).key("voice"),
        (None, SystemState::Recording) if t.style == Style::Net => stage::scope(&s.wave, t.accent).key("voice"),
        (None, SystemState::Recording) => stage::pulse(&s.wave, c.h * 0.5, t.accent).key("voice"),
        (None, SystemState::Transcribing) => dots(&t).key("dots"),
        // La bande s'efface : ne rien annoncer de nouveau.
        (None, _) => el().key("off"),
    };
    // Un signe est plus étroit que la voix ; la marge, elle, ne bouge pas.
    let cell = row().key("cell").w(if s.notice.is_some() && !t.ruled() { 56.0 } else { c.cell }).h(c.h);
    let cell = if t.ruled() && listening && !s.meter_bar { cell.items_end().pl(9.0).pb(c.h - base) } else { cell.center() };

    let wide = s.notice.is_none() && !s.preview.is_empty();
    let line = match &s.notice {
        // Un problème se lit en entier : deux petites lignes, pas une coupée.
        Some((_, why)) if s.bad => row().key("notice").w_full().h(c.h).mt(-top).center_y().child(
            text(why.clone()).key("why").w_full().font(theme::label()).color(t.ink).wrap().max_lines(2),
        ),
        Some((what, how)) => row()
            .key("notice")
            .items_baseline()
            .gap(10.0)
            .child(text(what.clone()).key("what").font(font).color(t.ink).max_w(200.0).truncate())
            .child(text(how.clone()).key("how").font(theme::label()).color(t.muted).shrink().truncate()),
        // Un état, pas des mots dictés : au crayon, sans curseur. Déjà tapé ou
        // jeté, rien : la bande s'efface sans annoncer autre chose.
        None if !wide => {
            let state = if matches!(s.state, SystemState::Recording | SystemState::Transcribing) { stage::words(s.state, "", false).0 } else { "" };
            row().key("line").child(text(state).key("state").font(font).color(t.muted))
        }
        None => row().key("line").grow(1.0).min_w(0.0).child(stage::write(&Line {
            state: if listening { s.state } else { SystemState::Transcribing },
            preview: &s.preview,
            // La voix est dans la case de gauche : ici, les mots ne bougent
            // que lorsqu'il en arrive d'autres.
            wave: &Wave::default(),
            width: FULL - c.cell - 36.0,
            unit: c.unit,
            lines: 1,
            t,
            meter_bar: false,
        })),
    };
    let cancel = (listening && !wide).then(|| {
        row()
            .key("cancel")
            .h(c.h)
            .center_y()
            .gap(7.0)
            .child(kit::keycaps("escape", t.muted, t.line, t.surface))
            .child(text(if s.talk { "pour finir" } else { "pour jeter" }).key("throw").font(theme::small()).color(t.muted))
    });
    let strip = match (&s.notice, wide) {
        (Some(_), _) if s.bad => strip("overlay", c.h, &t).w(FULL).live_region(LiveRegion::Polite),
        (Some(_), _) => strip("overlay", c.h, &t).max_w(FULL).live_region(LiveRegion::Polite),
        (None, true) => strip("overlay", c.h, &t).w(FULL),
        (None, false) => strip("overlay", c.h, &t).w(c.short),
    };
    strip
        .role("status")
        .label(spoken(s))
        .animate_layout()
        .motion(Spring::new(0.22, 0.0))
        .child(stage::ruling(t, c.unit, base, false))
        .children(t.ruled().then(|| el().key("margin").absolute(c.cell, 0.0).size(1.5, c.h).fill(t.margin)))
        .child(cell.child(mark))
        .child(
            row()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .h(c.h)
                .pt(top)
                .pl(if t.ruled() { 14.0 } else { 2.0 })
                .pr(22.0)
                .child(line),
        )
        .children(cancel.map(|e| e.pr(18.0)))
}

pub struct Pill {
    pub seconds: u64,
    pub accent: String,
    pub theme: String,
    pub look: Style,
}

pub fn clock(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

pub fn pill(s: &Pill, cx: &mut Cx<Pill>) -> El {
    theme::wear(s.look);
    row().w_full().h_full().center().child(tag(s, theme::is_dark(&s.theme, cx.system_dark())))
}

/// La session en cours : le point rouge de l'enregistrement, et sa durée.
fn tag(s: &Pill, dark: bool) -> El {
    let t = theme(dark, &s.accent);
    strip("pill", 34.0, &t)
        .role("status")
        .label(format!("Session en cours, {}", clock(s.seconds)))
        .center_y()
        .gap(8.0)
        .pl(13.0)
        .pr(15.0)
        .child(el().key("dot").size(9.0, 9.0).radius(4.5).fill(t.margin))
        .child(text(clock(s.seconds)).key("clock").font(theme::strong().features("'tnum' 1")).color(t.ink))
}

/// « bottom-center » → bord et alignement. Une valeur inconnue va en bas au centre.
pub fn placement(position: &str) -> (ScreenEdge, Align) {
    let edge = if position.starts_with("top") { ScreenEdge::Top } else { ScreenEdge::Bottom };
    let align = match position.rsplit('-').next() {
        Some("left") => Align::Start,
        Some("right") => Align::End,
        _ => Align::Center,
    };
    (edge, align)
}

/// Planche des bandes, pour les captures (`--snap … --scene bande`) et les
/// tests : chaque état sur un fond clair et sur un fond sombre. Jamais montrée
/// dans l'app réelle.
pub mod board {
    use super::*;
    use rune::{App, AppSpec, col};

    pub struct Board {
        pub look: Style,
        pub dark: bool,
    }

    fn init() -> Board {
        let var = |name| std::env::var(name).unwrap_or_default();
        Board { look: Style::from_id(&var("FLASH_LOOK")), dark: var("FLASH_THEME") != "light" }
    }

    pub fn run() {
        App::new(AppSpec::<Board> { scenes: &[("bande", |_| ())], fonts: theme::FONTS, families: ("Andika", "Menlo"), ..AppSpec::new("Bande", (1040.0, 720.0), init, view) }).run();
    }

    /// Les états par lesquels passe la bande, et ceux qui la mettent à mal.
    pub fn states(look: Style) -> Vec<(&'static str, Hud)> {
        use SystemState::{Paused, Recording, Transcribing};
        let hud = |state, wave, preview: &str, notice: Option<(&str, &str)>| Hud {
            state,
            preview: preview.into(),
            notice: notice.map(|(a, b)| (a.into(), b.into())),
            look,
            ..Hud::new(Wave::sample(wave))
        };
        let long = "Compte rendu de la réunion : le client valide la maquette mais demande que le bouton de paiement soit visible sans défiler, et Kossi s'en occupe avant mardi";
        vec![
            ("silence", hud(Recording, 0, "", None)),
            ("voix", hud(Recording, 8, "", None)),
            ("mots", hud(Recording, 7, "Salut Aïcha, je te", None)),
            ("long", hud(Recording, 11, long, None)),
            ("barre", Hud { meter_bar: true, ..hud(Recording, 8, "", None) }),
            ("écrit", hud(Transcribing, 0, "", None)),
            ("écrit-mots", hud(Transcribing, 0, "Salut Aïcha, je te confirme la livraison", None)),
            ("pause", hud(Paused, 0, "", Some(("En pause", "Ctrl + Maj + P pour reprendre")))),
            ("raté", Hud { bad: true, ..hud(Transcribing, 0, "", Some(("Problème", "Aucun micro trouvé. Branche un micro ou choisis-en un autre dans les réglages."))) }),
            ("ouvre", hud(Transcribing, 0, "", Some(("Spotify", "s'ouvre")))),
        ]
    }

    /// Une conversation : ce qu'on entend, ce qui se fait, ce qui est demandé.
    pub fn talk(look: Style) -> Vec<(&'static str, Hud)> {
        let hud = |wave, preview: &str, why: Option<&str>| Hud {
            state: SystemState::Recording,
            preview: preview.into(),
            notice: why.map(|w| (String::new(), w.into())),
            bad: why.is_some(),
            calm: true,
            talk: true,
            look,
            ..Hud::new(Wave::sample(wave))
        };
        vec![
            ("écoute", hud(0, "", None)),
            ("entend", hud(8, "Réponds à Paul que", None)),
            ("fait", hud(0, "", Some("J'ai compris : « Can you please open Telegram and write to Paul that I am coming? »"))),
            ("demande", Hud { calm: false, ..hud(0, "", Some("Cliquer sur « Envoyer » ? Dis « c'est d'accord », ou non.")) }),
            ("dit", Hud { done: true, ..hud(0, "", Some("Le message est envoyé à Paul.")) }),
        ]
    }

    fn talking(s: &Board) -> El {
        let said = "Léa propose une randonnée sur la côte en juin et demande si tu viens. Kate dit que le client aime la direction, mais veut plus de couleurs et une animation plus variée. Elle attend une nouvelle version au plus vite.";
        let side = |key: &'static str, back: u32| {
            let t = Theme::new(s.dark, "blue");
            col()
                .key(key)
                .w(SIZE.0)
                .h_full()
                .fill(Color::srgb(back))
                .children(talk(s.look).iter().map(|(name, h)| row().key(*name).w_full().h(72.0).center().child(band(h, s.dark))))
                .child(row().key("hand").w_full().h(60.0).center().child(el().size(52.0, 52.0).child(crate::ui::pointer::hand(&t))))
                .child(row().key("said").w_full().h(260.0).center().child(el().size(396.0, 260.0).child(crate::ui::pointer::page(&t, said))))
        };
        row().w_full().h_full().child(side("clair", 0xF4F5F7)).child(side("sombre", 0x0B0C0F))
    }

    pub fn view(s: &Board, _: &mut Cx<Board>) -> El {
        theme::wear(s.look);
        if std::env::var_os("FLASH_TALK").is_some() {
            return talking(s);
        }
        let side = |key: &'static str, back: u32| {
            let pills = [754, 3725].map(|seconds| Pill { seconds, accent: "blue".into(), theme: String::new(), look: s.look });
            col()
                .key(key)
                .w(SIZE.0)
                .h_full()
                .fill(Color::srgb(back))
                .children(states(s.look).iter().map(|(name, h)| row().key(*name).w_full().h(72.0).center().child(band(h, s.dark))))
                .child(row().key("pills").w_full().h(60.0).center().gap(24.0).children(pills.iter().map(|p| tag(p, s.dark).key(clock(p.seconds)))))
        };
        row().w_full().h_full().child(side("clair", 0xF4F5F7)).child(side("sombre", 0x0B0C0F))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use rune::{Env, Runtime};

    fn drawn(h: Hud) -> Runtime<Hud> {
        let mut rt = Runtime::new(h, hud, SIZE, Env::new(true, 2.0));
        (0..20).for_each(|i| _ = rt.frame(f64::from(i) * 0.05));
        rt
    }
    fn rect(rt: &Runtime<Hud>, end: &str) -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.path.ends_with(end)).unwrap_or_else(|| panic!("{end} absent")).rect
    }

    #[test]
    fn nothing_leaves_the_band_in_any_state() {
        for look in Style::ALL {
            for (name, h) in board::states(look).into_iter().chain(board::talk(look)) {
                // Des mots dictés, ou un problème à comprendre.
                let has_words = h.bad || (h.notice.is_none() && !h.preview.is_empty());
                let rt = drawn(h);
                let [x, y, w, height] = rect(&rt, "overlay");
                assert!(x >= EDGE - 0.5 && x + w <= SIZE.0 - EDGE + 0.5, "{look:?} {name} : {x} + {w}");
                assert!(y >= 14.0 && y + height <= SIZE.1 - 14.0, "{look:?} {name} : l'ombre est coupée");
                assert_eq!(has_words, (w - FULL).abs() < 1.0, "{look:?} {name} : large seulement pour lire");
                for e in rt.elements().into_iter().filter(|e| e.text.as_deref().is_some_and(|t| !t.is_empty())) {
                    let [tx, _, tw, _] = e.rect;
                    // Seuls les vieux mots sortent, par la gauche.
                    assert!(tx + tw <= x + w && (name == "long" || tx > x), "{look:?} {name} : « {:?} » dépasse", e.text);
                }
            }
        }
    }

    #[test]
    fn each_state_says_its_own_thing() {
        let texts = |h: Hud| drawn(h).elements().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join("|");
        let at = |name: &str| texts(board::states(Style::Net).into_iter().find(|s| s.0 == name).unwrap().1);
        assert!(at("silence").contains("Je t'écoute.") && at("silence").contains("pour jeter"));
        assert!(!at("mots").contains("pour jeter"), "les mots prennent la place");
        assert!(at("écrit").contains("J'écris…") && !at("écrit").contains("pour jeter"), "trop tard pour jeter");
        assert!(at("pause").contains("En pause") && at("pause").contains("Ctrl + Maj + P pour reprendre"));
        // Pendant qu'elle s'efface, elle n'annonce pas « Prêt ».
        let gone = texts(Hud::new(Wave::default()));
        assert!(!gone.contains("Prêt"), "{gone}");
    }

    #[test]
    fn the_voice_keeps_its_place_when_words_come() {
        let cell = |name: &str| {
            let (_, h) = board::states(Style::Net).into_iter().find(|s| s.0 == name).unwrap();
            let rt = drawn(Hud { align: Align::Start, ..h });
            rect(&rt, "voice")
        };
        assert_eq!(cell("silence"), cell("mots"));
        assert_eq!(cell("mots"), cell("long"));
    }

    #[test]
    fn positions_and_clock() {
        assert!(matches!(placement("top-left"), (ScreenEdge::Top, Align::Start)));
        assert!(matches!(placement("bottom-right"), (ScreenEdge::Bottom, Align::End)));
        assert!(matches!(placement("??"), (ScreenEdge::Bottom, Align::Center)));
        assert_eq!(clock(65), "01:05");
        assert_eq!(clock(3725), "1:02:05");
    }
}
