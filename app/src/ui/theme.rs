//! Couleurs et écritures des trois apparences. La structure des pages est la
//! même partout : une apparence ne change que ce qui est ici, les surfaces
//! (`kit::panel`) et le dessin de la voix (`stage`).
//!
//! - Cahier (par défaut) : réglure Seyès, marge rouge, encre ; une ardoise en
//!   sombre.
//! - Net : la page est un panneau posé sur un fond plus profond, des cartes
//!   grises et douces, un bouton principal noir, la voix en points lumineux.
//!   D'après Hex (github.com/anomalyco/hex).
//! - Contraste : noir et blanc, plus grand, bords épais.

use rune::{Color, Family, TextStyle};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};
use std::cell::Cell;
use std::sync::OnceLock;

pub static FONTS: &[&[u8]] = &[
    include_bytes!("../../assets/fonts/Andika-Regular.ttf"),
    include_bytes!("../../assets/fonts/Andika-Bold.ttf"),
    include_bytes!("../../assets/fonts/PlaywriteFR.ttf"),
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style {
    #[default]
    Cahier,
    Net,
    Contraste,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Cahier, Self::Net, Self::Contraste];

    /// Identifiant enregistré dans les réglages.
    pub fn id(self) -> &'static str {
        match self {
            Self::Net => "net",
            Self::Cahier => "cahier",
            Self::Contraste => "contraste",
        }
    }
    pub fn from_id(id: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Net => "Net",
            Self::Cahier => "Cahier",
            Self::Contraste => "Contraste",
        }
    }
}

thread_local! {
    static WORN: Cell<Style> = const { Cell::new(Style::Cahier) };
}

/// L'apparence de tout ce qui se construit ensuite sur ce fil. Chaque vue
/// racine l'appelle en premier.
pub fn wear(s: Style) {
    WORN.set(s);
}
pub fn style() -> Style {
    WORN.get()
}
/// Construit `f` dans une autre apparence, puis revient (aperçus du choix).
pub fn wearing<T>(s: Style, f: impl FnOnce() -> T) -> T {
    let before = WORN.replace(s);
    let out = f();
    WORN.set(before);
    out
}

/// Encres : (id, nom, craie sur ardoise, encre sur papier). Les identifiants
/// sont ceux des réglages déjà enregistrés.
pub const ACCENTS: [(&str, &str, u32, u32); 5] = [
    ("blue", "Bleu", 0x9CC9F5, 0x1F3FB0),
    ("purple", "Violet", 0xCDB6F5, 0x6A2C91),
    ("green", "Vert", 0xA9DBA0, 0x0B6B3A),
    ("orange", "Orange", 0xF6C383, 0xA84A08),
    ("pink", "Rose", 0xF7AECB, 0xB3246B),
];

/// Les mêmes dans Net, plus vives : elles n'y servent qu'aux petits signaux.
const SIGNALS: [(u32, u32); 5] = [(0xA3B8FF, 0x3B5BF0), (0xCDB8FF, 0x7440E8), (0x8EDBA9, 0x0B7F45), (0xFFC28A, 0xB9510A), (0xFFADCD, 0xCB2C74)];

pub fn accent(id: &str, dark: bool) -> Color {
    let i = ACCENTS.iter().position(|a| a.0 == id).unwrap_or(0);
    let (on_dark, on_light) = if style() == Style::Net { SIGNALS[i] } else { (ACCENTS[i].2, ACCENTS[i].3) };
    Color::srgb(if dark { on_dark } else { on_light })
}

/// Le réglage « Thème », ou celui du système.
pub fn is_dark(setting: &str, system: bool) -> bool {
    match setting {
        "light" => false,
        "dark" => true,
        _ => system,
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub style: Style,
    /// Fond de la navigation.
    pub rail: Color,
    /// Fond des cartes (`kit::panel`).
    pub surface: Color,
    /// Marge intérieure des rangées d'un panneau : nulle dans le cahier, où
    /// elles sont posées à même la page.
    pub inset: f32,
    /// Arrondi des cartes, et celui des petites pièces.
    pub radius: f32,
    pub round: f32,
    /// Blanc autour de la page, posée comme un panneau sur le fond de la
    /// navigation. Nul : la page va jusqu'aux bords de la fenêtre.
    pub gutter: f32,
    /// Épaisseur des bords.
    pub edge: f32,
    /// Le papier, ou l'ardoise.
    pub page: Color,
    /// Fond des petits contrôles.
    pub raised: Color,
    /// Ligne forte de la réglure ; sépare aussi les rangées.
    pub line: Color,
    /// Interlignes.
    pub fine: Color,
    /// Trait de marge, et règle rouge sous les titres.
    pub margin: Color,
    pub ink: Color,
    /// Crayon de papier.
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Le bouton principal d'une page.
    pub primary: Color,
    pub on_primary: Color,
    pub danger: Color,
    /// Surligneur.
    pub hover: Color,
    /// Le buvard glissé dans la page.
    pub blotter: Color,
}

impl Theme {
    pub fn new(dark: bool, accent_id: &str) -> Self {
        let accent = accent(accent_id, dark);
        let style = style();
        match style {
            Style::Net => return Self::net(dark, accent),
            Style::Contraste => return Self::contrast(dark, accent),
            Style::Cahier => {}
        }
        if dark {
            Self {
                dark,
                style,
                rail: Color::srgb(0x272C30),
                surface: Color::srgb(0x272C30),
                inset: 0.0,
                radius: 3.0,
                round: 3.0,
                gutter: 0.0,
                edge: 1.0,
                page: Color::srgb(0x272C30),
                raised: Color::srgb(0x33393E),
                line: Color::srgb(0x545D64),
                fine: Color::srgb(0x363D42),
                margin: Color::srgb(0xC4606C),
                ink: Color::srgb(0xF4F2EC),
                muted: Color::srgb(0xAEB6BA),
                accent,
                on_accent: Color::srgb(0x1C2023),
                primary: accent,
                on_primary: Color::srgb(0x1C2023),
                danger: Color::srgb(0xFF9C98),
                hover: Color::WHITE.alpha(0.06),
                blotter: Color::srgb(0x4A3A40),
            }
        } else {
            Self {
                dark,
                style,
                rail: Color::srgb(0xFDFDFE),
                surface: Color::srgb(0xFDFDFE),
                inset: 0.0,
                radius: 3.0,
                round: 3.0,
                gutter: 0.0,
                edge: 1.0,
                page: Color::srgb(0xFDFDFE),
                raised: Color::srgb(0xF2F3FA),
                line: Color::srgb(0xB4AEDC),
                fine: Color::srgb(0xDDE6F4),
                margin: Color::srgb(0xE4576E),
                ink: Color::srgb(0x1A2140),
                muted: Color::srgb(0x5B617B),
                accent,
                on_accent: Color::WHITE,
                primary: accent,
                on_primary: Color::WHITE,
                danger: Color::srgb(0xC2142F),
                hover: Color::srgb(0xFFF0A3).alpha(0.65),
                blotter: Color::srgb(0xF8D5DA),
            }
        }
    }

    fn net(dark: bool, accent: Color) -> Self {
        let c = |light, night| Color::srgb(if dark { night } else { light });
        Self {
            dark,
            style: Style::Net,
            rail: c(0xFAFAFA, 0x080808),
            surface: c(0xF8F8F8, 0x1C1C1C),
            inset: 16.0,
            radius: 8.0,
            round: 6.0,
            gutter: 8.0,
            edge: 1.0,
            page: c(0xFFFFFF, 0x161616),
            raised: c(0xFFFFFF, 0x282828),
            line: c(0xE6E6E6, 0x2A2A2A),
            fine: c(0xEEEEEE, 0x232323),
            margin: c(0xCF2F38, 0xF2706F),
            ink: c(0x161616, 0xF3F3F3),
            muted: c(0x5C5C5C, 0xA3A3A3),
            accent,
            on_accent: c(0xFFFFFF, 0x101010),
            primary: c(0x202020, 0xEDEDED),
            on_primary: c(0xFFFFFF, 0x161616),
            danger: c(0xC2142F, 0xFF8F8B),
            hover: if dark { Color::WHITE.alpha(0.05) } else { Color::BLACK.alpha(0.04) },
            blotter: c(0xF8F8F8, 0x1C1C1C),
        }
    }

    fn contrast(dark: bool, accent: Color) -> Self {
        let c = |light, night| Color::srgb(if dark { night } else { light });
        Self {
            dark,
            style: Style::Contraste,
            rail: c(0xFFFFFF, 0x000000),
            surface: c(0xFFFFFF, 0x000000),
            inset: 18.0,
            radius: 6.0,
            round: 4.0,
            gutter: 0.0,
            edge: 2.0,
            page: c(0xFFFFFF, 0x000000),
            raised: c(0xECEDEF, 0x26282C),
            line: c(0x4A4D55, 0x9A9FA9),
            fine: c(0xC9CBD1, 0x3B3E45),
            margin: c(0xB3001B, 0xFF8080),
            ink: c(0x000000, 0xFFFFFF),
            muted: c(0x33363D, 0xDADCE1),
            accent,
            on_accent: c(0xFFFFFF, 0x000000),
            primary: accent,
            on_primary: c(0xFFFFFF, 0x000000),
            danger: c(0xA80019, 0xFF9B9B),
            hover: if dark { Color::WHITE.alpha(0.16) } else { Color::BLACK.alpha(0.09) },
            blotter: c(0xECEDEF, 0x1C1E21),
        }
    }

    /// Fond de ce qui est choisi dans une liste ou la navigation.
    pub fn picked(&self) -> Color {
        self.ink.alpha(match (self.style, self.dark) {
            (_, true) => 0.10,
            (Style::Net, false) => 0.09,
            _ => 0.07,
        })
    }
    /// Un trait à la couleur double-t-il ce fond ? Contraste ne se fie pas à
    /// une nuance de gris.
    pub fn barred(&self) -> bool {
        self.style == Style::Contraste
    }

    /// La page a-t-elle une réglure et une marge ?
    pub fn ruled(&self) -> bool {
        self.style == Style::Cahier
    }

    pub fn kit(&self) -> Kit {
        let seed = PaletteSeed { bg: self.page, fg: self.ink, accent: self.accent };
        let mut k = Kit::from_palette_focus(seed, PaletteFocus::Accent);
        if !self.dark {
            // Sur fond blanc, les teintes calculées par le kit tirent au cyan
            // et les pastilles virent au noir.
            k.c.bg_button_neutral = self.raised;
            k.c.layer_01 = self.raised;
            k.c.layer_02 = self.raised;
            if self.style == Style::Net {
                // Le creux d'un choix à plusieurs cases.
                k.c.layer_01 = self.fine;
                k.c.layer_02 = self.fine;
            }
            k.c.knob = Color::WHITE;
            k.c.knob_on = Color::WHITE;
        } else if !self.ruled() {
            // Sur un panneau sombre, un bouton neutre doit rester un bouton.
            k.c.bg_button_neutral = self.ink.alpha(0.13);
            k.c.border_muted = self.ink.alpha(0.24);
        }
        // Les pièces du kit suivent l'écriture et les arrondis de l'apparence.
        let family = face_family();
        for f in [
            &mut k.ty.ui,
            &mut k.ty.ui_medium,
            &mut k.ty.ui_compact,
            &mut k.ty.small,
            &mut k.ty.small_medium,
            &mut k.ty.body,
            &mut k.ty.body_medium,
            &mut k.ty.text_small,
            &mut k.ty.text_small_medium,
            &mut k.ty.text_xsmall,
            &mut k.ty.text_xsmall_medium,
        ] {
            *f = f.family(family);
        }
        k
    }
}

/// Hauteur d'une minuscule de l'écriture cursive, en part de la taille de
/// police : dans un cahier Seyès, elle remplit un interligne.
pub const X_HEIGHT: f32 = 0.515;

fn family(name: &'static str, slot: &'static OnceLock<Family>) -> Family {
    *slot.get_or_init(|| Family::intern(name))
}

/// La police des textes et des commandes.
pub fn face_family() -> Family {
    static ANDIKA: OnceLock<Family> = OnceLock::new();
    static INTER: OnceLock<Family> = OnceLock::new();
    if style() == Style::Cahier { family("Andika", &ANDIKA) } else { family("Inter", &INTER) }
}

/// Une taille de texte. Contraste agrandit tout.
fn face(size: f32, line: f32, weight: f32) -> TextStyle {
    let (k, size) = match style() {
        Style::Cahier => (1.0, size),
        // Inter paraît plus grand qu'Andika à taille égale.
        Style::Net => (1.0, size - 0.5),
        Style::Contraste => (1.12, size),
    };
    // Andika n'a que deux graisses.
    let weight = if style() == Style::Cahier && weight > 400.0 { 700.0 } else { weight };
    TextStyle::new(size * k, weight).family(face_family()).lh((line * k).round())
}

/// Où tombe la ligne de base dans une ligne de `hand` (métriques des polices :
/// au-dessus et au-dessous de la ligne).
pub fn baseline(font: &TextStyle) -> f32 {
    let (above, below) = if style() == Style::Cahier { (1.55, 0.607) } else { (0.969, 0.241) };
    font.line_px() / 2.0 + font.size * (above - below) / 2.0
}

/// L'écriture des mots dictés, de la date et des titres : la cursive de
/// l'école dans le cahier, un texte net ailleurs. `size` : celle du cahier.
pub fn hand(size: f32, line: f32) -> TextStyle {
    static CURSIVE: OnceLock<Family> = OnceLock::new();
    match style() {
        Style::Cahier => TextStyle::new(size, 400.0).family(family("Playwrite FR Moderne", &CURSIVE)).lh(line),
        Style::Net => TextStyle::new(size * 0.86, 500.0).family(face_family()).tracking(-0.012 * size).lh(line),
        Style::Contraste => TextStyle::new(size * 0.96, 600.0).family(face_family()).tracking(-0.01 * size).lh(line),
    }
}
/// Le titre d'une page.
pub fn title() -> TextStyle {
    match style() {
        Style::Cahier => hand(25.0, 48.0),
        Style::Net => TextStyle::new(22.0, 600.0).family(face_family()).tracking(-0.3).lh(30.0),
        Style::Contraste => TextStyle::new(28.0, 600.0).family(face_family()).tracking(-0.3).lh(36.0),
    }
}
/// Le titre d'une partie de page.
pub fn heading() -> TextStyle {
    face(15.0, 22.0, 600.0)
}
pub fn label() -> TextStyle {
    face(14.5, 21.0, if style() == Style::Cahier { 400.0 } else { 500.0 })
}
pub fn strong() -> TextStyle {
    face(14.5, 21.0, 600.0)
}
pub fn body() -> TextStyle {
    face(14.5, 23.0, 400.0)
}
pub fn small() -> TextStyle {
    face(13.0, 19.0, 400.0)
}
/// Chiffres alignés : durées, tailles, pourcentages.
pub fn number() -> TextStyle {
    small().features("'tnum' 1")
}
