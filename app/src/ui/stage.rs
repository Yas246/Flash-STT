//! La signature de l'app : ta voix écrit des boucles, comme les lignes
//! d'écriture de l'école, puis tes mots prennent leur place. Une syllabe
//! forte fait un grand « l », une faible un petit « e », un silence lève le
//! stylo. La même main écrit dans la page et dans la bande de l'overlay.

use std::sync::{Arc, Mutex, PoisonError};

use rune::{Color, Cycle, El, InlineBox, Live, Shape, Spring, col, el, row, text};

use super::theme::{self, Theme};
use crate::state::SystemState;

/// Le volume est mesuré toutes les 50 ms.
pub const STEP_MS: u64 = 50;
/// Une boucle toutes les 3 mesures : à peu près une par syllabe.
const STEPS: usize = 3;
/// En dessous, c'est la pièce qu'on entend, pas une voix.
const QUIET: f32 = 0.3;
/// Boucles gardées quand un aperçu arrive : ce qui a été dit pendant qu'il
/// se calculait.
const LATE: usize = 5;
const MOST: usize = 160;
/// Mesures gardées pour la voix en direct : maintenant, puis 50 ms plus tôt…
const RECENT: usize = 6;
/// Traits de la voix en direct, du milieu vers le bord.
const HALF: usize = 4;
/// Points du champ de Net, du milieu vers le haut.
const ROWS: usize = 4;
/// Un trait de la voix en direct ne descend pas plus bas : il devient un point.
const FLOOR: f32 = 0.125;
/// Boucles qui tiennent dans la marge ; ensuite, le stylo reprend à gauche.
const IN_MARGIN: usize = 4;

/// Une syllabe : sa hauteur de 0 à 1, et les mesures qui la composent. Une
/// hauteur nulle : le stylo est levé.
#[derive(Clone, Copy, Default)]
struct Syllable {
    peak: f32,
    steps: [f32; STEPS],
}

#[derive(Default)]
struct Pen {
    loops: Vec<Syllable>,
    now: [f32; STEPS],
    steps: usize,
    /// Boucles écrites depuis la page blanche, lues ou non.
    written: usize,
}

/// La voix, partagée par la fenêtre et l'overlay.
#[derive(Clone)]
pub struct Wave {
    pen: Arc<Mutex<Pen>>,
    pub level: Live<f32>,
    /// Les dernières mesures, prêtes à étirer un trait (de `FLOOR` à 1).
    recent: [Live<f32>; RECENT],
    /// L'éclat de chaque point du champ : par mesure, puis du milieu au bord.
    field: [[Live<f32>; ROWS]; RECENT],
}

/// L'éclat d'un point, à `row` points du milieu.
fn glow(level: f32, row: usize) -> f32 {
    (level * (ROWS as f32 + 0.4) - row as f32).clamp(0.14, 1.0)
}

impl Default for Wave {
    fn default() -> Self {
        Self { pen: Arc::default(), level: Live::new(0.0), recent: std::array::from_fn(|_| Live::new(FLOOR)), field: std::array::from_fn(|_| std::array::from_fn(|r| Live::new(glow(FLOOR, r)))) }
    }
}

impl Wave {
    /// Volume perçu : la voix normale (RMS 0,02 à 0,1) occupe toute l'échelle.
    pub fn height(rms: f32) -> f32 {
        (rms.max(0.0) * 8.0).sqrt().min(1.0)
    }

    fn pen<T>(&self, f: impl FnOnce(&mut Pen) -> T) -> T {
        f(&mut self.pen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Nouvelle mesure. Vrai si le stylo a écrit : il faut redessiner.
    pub fn push(&self, rms: f32) -> bool {
        let h = Self::height(rms);
        self.level.set(h);
        for i in (1..RECENT).rev() {
            self.recent[i].set(self.recent[i - 1].get());
        }
        // Adouci en bas : le bruit de la pièce frémit à peine.
        self.recent[0].set(h.powf(1.6).max(FLOOR));
        self.light();
        self.pen(|p| {
            p.now[p.steps] = h;
            p.steps += 1;
            if p.steps < STEPS {
                return false;
            }
            p.steps = 0;
            let steps = p.now.map(|h| ((h - QUIET) / (1.0 - QUIET)).max(0.0));
            let peak = steps.into_iter().fold(0.0, f32::max);
            let up = peak == 0.0;
            if up && p.loops.last().is_none_or(|l| l.peak == 0.0) {
                return false;
            }
            p.loops.push(Syllable { peak, steps });
            p.written += 1;
            if p.loops.len() > MOST {
                p.loops.drain(..MOST / 2);
            }
            true
        })
    }

    /// Le champ de points suit les dernières mesures.
    fn light(&self) {
        for (level, column) in self.recent.iter().zip(&self.field) {
            for (r, dot) in column.iter().enumerate() {
                dot.set(glow(level.get(), r));
            }
        }
    }

    /// Un aperçu est arrivé : ses mots remplacent les boucles.
    pub fn read(&self) {
        self.pen(|p| {
            let n = p.loops.len().saturating_sub(LATE);
            p.loops.drain(..n);
        });
    }

    /// Page blanche.
    pub fn rest(&self) {
        self.pen(|p| *p = Pen::default());
        self.level.set(0.0);
        self.recent.iter().for_each(|l| _ = l.set(FLOOR));
        self.light();
    }

    /// Boucles écrites par une voix, silences non comptés.
    pub fn voiced(&self) -> usize {
        self.pen(|p| p.loops.iter().filter(|l| l.peak > 0.0).count())
    }

    /// Pas le moindre bruit : le micro est coupé, pas la pièce silencieuse.
    pub fn is_flat_line(&self) -> bool {
        self.level.get() <= f32::EPSILON
    }

    pub fn is_flat(&self) -> bool {
        self.pen(|p| p.loops.is_empty() && p.steps == 0)
    }

    /// Démonstration (captures) : une phrase qui se prononce.
    pub fn sample(n: usize) -> Self {
        let w = Self::default();
        // Attaque franche puis chute, comme une vraie syllabe.
        let said = [
            [0.3, 0.5, 0.35], [0.9, 0.7, 0.5], [0.3, 0.12, 0.2], [0.55, 0.7, 0.3], [0.0; 3],
            [0.1, 0.25, 0.2], [0.8, 0.62, 0.7], [0.45, 0.2, 0.06], [0.0; 3],
            [0.35, 0.6, 0.55], [1.0, 0.85, 0.5], [0.35, 0.28, 0.1], [0.2, 0.05, 0.14], [0.75, 0.5, 0.2], [0.0; 3],
            [0.22, 0.4, 0.3], [0.65, 0.9, 0.6], [0.3, 0.15, 0.04],
        ];
        w.pen(|p| {
            p.loops = said.iter().cycle().take(n).map(|s| Syllable { peak: s.iter().copied().fold(0.0, f32::max), steps: *s }).collect();
            p.written = n;
        });
        w.level.snap(0.62);
        if n > 0 {
            w.recent.iter().zip([0.78, 1.0, 0.42, 0.62, 0.3, 0.16]).for_each(|(l, h)| _ = l.snap(h));
            for (level, column) in w.recent.iter().zip(&w.field) {
                column.iter().enumerate().for_each(|(r, dot)| _ = dot.snap(glow(level.get(), r)));
            }
        }
        w
    }

    /// Les `max` dernières boucles, coupées en « mots » par les silences.
    fn words(&self, max: usize) -> Vec<Vec<Syllable>> {
        self.pen(|p| cut(&p.loops[p.loops.len().saturating_sub(max)..]))
    }

    /// Ce que le stylo vient d'écrire dans la marge, depuis son dernier retour
    /// à gauche.
    fn margin(&self) -> Vec<Vec<Syllable>> {
        self.pen(|p| {
            let n = if p.written == 0 { 0 } else { (p.written - 1) % IN_MARGIN + 1 };
            cut(&p.loops[p.loops.len().saturating_sub(n)..])
        })
    }
}

fn cut(loops: &[Syllable]) -> Vec<Vec<Syllable>> {
    loops.split(|l| l.peak == 0.0).flat_map(|w| w.chunks(6)).filter(|w| !w.is_empty()).map(<[Syllable]>::to_vec).collect()
}

/// Largeur d'une boucle et du petit trait qui la suit, en interlignes.
const LOOP: f32 = 0.86;
/// D'un trait à l'autre dans la forme d'onde, et épaisseur du trait.
const PITCH: f32 = 0.4;
const BAR: f32 = 0.2;

/// Des boucles liées, tracées d'un seul geste. `u` : un interligne.
fn loops(word: &[Syllable], u: f32, thick: f32, color: Color) -> (f32, f32, El) {
    if theme::style() != theme::Style::Cahier {
        return if theme::style() == theme::Style::Net { points(word, u, color) } else { bars(word, u, color) };
    }
    const N: usize = 18;
    // La boîte reste sous la hauteur de ligne, sinon elle décalerait le
    // texte ; un grand « l » dépasse un peu au-dessus.
    let (step, up) = (u * LOOP, u * 2.6);
    let w = step * (word.len() as f32 + 0.7);
    let mut pts = Vec::with_capacity(word.len() * N + 2);
    for (i, said) in word.iter().enumerate() {
        let h = u * (0.95 + 1.95 * said.peak.clamp(0.0, 1.0));
        let wide = step * 0.24 + h * 0.07;
        for k in 0..N {
            let a = k as f32 / N as f32 * std::f32::consts::TAU;
            let y = h * (1.0 - a.cos()) / 2.0;
            // Le trait monte à droite, passe par le haut et redescend à
            // gauche : la boucle d'un « l », un peu penchée.
            pts.push([step * (i as f32 + 0.25 + a / std::f32::consts::TAU) + wide * a.sin() + y * 0.1, up - y]);
        }
    }
    let end = step * (word.len() as f32 + 0.25);
    pts.push([end, up]);
    pts.push([end + step * 0.4, up - u * 0.18]);
    let shape = Shape::new().stroke(pts, thick, color);
    (w, up, el().a11y_hidden().size(w, up).shape(shape))
}

/// Hors du cahier : une forme d'onde, un trait par mesure de 50 ms. Un creux
/// dans une syllabe se voit : le trait devient un point.
fn bars(word: &[Syllable], u: f32, color: Color) -> (f32, f32, El) {
    let (thick, pitch, up) = (u * BAR, u * PITCH, u * 1.9);
    let w = pitch * (word.len() * STEPS) as f32;
    // Centré sur le milieu des minuscules.
    let mid = up - u * 0.62;
    let s = word.iter().flat_map(|l| l.steps).enumerate().fold(Shape::new(), |s, (i, level)| {
        let (x, half) = (pitch * (i as f32 + 0.5), (u * 1.05 * level.clamp(0.0, 1.0)).max(0.01));
        s.stroke(vec![[x, mid - half], [x, mid + half]], thick, color)
    });
    (w, up, el().a11y_hidden().size(w, up).shape(s))
}

/// Dans Net : les mêmes mesures en colonnes de points.
fn points(word: &[Syllable], u: f32, color: Color) -> (f32, f32, El) {
    let (dot, pitch, up) = (u * 0.23, u * PITCH, u * 1.9);
    let w = pitch * (word.len() * STEPS) as f32;
    let mid = up - u * 0.62;
    let mut s = Shape::new();
    for (i, level) in word.iter().flat_map(|l| l.steps).enumerate() {
        let x = pitch * (i as f32 + 0.5);
        let most = (level.clamp(0.0, 1.0) * 2.6).round() as i32;
        for r in -most..=most {
            let y = mid + pitch * r as f32;
            s = s.stroke(vec![[x, y - 0.01], [x, y + 0.01]], dot, color.alpha(if r == 0 { 1.0 } else { 1.0 - 0.22 * r.abs() as f32 }));
        }
    }
    (w, up, el().a11y_hidden().size(w, up).shape(s))
}

/// La voix en direct dans Net : un petit écran de points. Le milieu est
/// maintenant ; le son s'éloigne vers les bords. Au repos, une ligne luit.
pub fn scope(w: &Wave, color: Color) -> El {
    const DOT: f32 = 2.6;
    const GAP: f32 = 1.6;
    row().a11y_hidden().gap(GAP).children((0..RECENT * 2 - 1).map(|c| {
        let column = &w.field[c.abs_diff(RECENT - 1)];
        col().key(c.to_string()).gap(GAP).children((0..ROWS * 2 - 1).map(|r| {
            let level = column[r.abs_diff(ROWS - 1)].smooth(Spring::new(0.12, 0.0));
            el().key(r.to_string()).size(DOT, DOT).radius(DOT / 2.0).fill(color).live_opacity(level)
        }))
    }))
}

/// La voix en direct, sans rien d'autre : toujours à la même place, elle
/// grandit quand on parle et se tasse en points dans le silence. Au milieu,
/// maintenant ; vers les bords, les 150 dernières millisecondes.
pub fn pulse(w: &Wave, h: f32, color: Color) -> El {
    let thick = h * FLOOR;
    row().a11y_hidden().h(h).center_y().gap(thick).children((0..HALF * 2 - 1).map(|i| {
        let ago = i.abs_diff(HALF - 1);
        el().key(i.to_string()).size(thick, h).radius(thick / 2.0).fill(color).live_h_frac(w.recent[ago].smooth(Spring::new(0.1, 0.0)))
    }))
}

/// La même chose dans la marge du cahier : le stylo y écrit quelques boucles
/// puis reprend à gauche, et sa pointe appuie autant que la voix. Le bas de la
/// boîte est la ligne de base.
pub fn scribble(w: &Wave, u: f32, color: Color) -> El {
    let tip = u * 0.7;
    let nib = el()
        .key("nib")
        .size(tip, tip)
        .center()
        .mb(-tip * 0.3)
        .ml(-u * 0.35)
        .child(el().size(tip, tip).radius(tip / 2.0).fill(color).live_scale(w.recent[0].smooth(Spring::new(0.1, 0.0))))
        .child(el().absolute(tip * 0.25, tip * 0.25).size(tip * 0.5, tip * 0.5).radius(tip * 0.25).fill(color));
    row()
        .a11y_hidden()
        .h(u * 2.6)
        .items_end()
        .children(w.margin().iter().enumerate().map(|(i, word)| loops(word, u, stroke(u), color).2.key(format!("m{i}"))))
        .child(nib)
}

/// La voix en simple barre de niveau.
pub fn meter(w: &Wave, width: f32, t: &Theme) -> El {
    el().a11y_hidden().size(width, 6.0).radius(3.0).fill(t.muted.alpha(0.28)).child(
        el().key("meter-fill").w_full().h_full().radius(3.0).fill(t.accent).origin(0.0, 0.5).live_w_frac(w.level.smooth(Spring::new(0.12, 0.0))),
    )
}

/// Épaisseur du trait de plume.
fn stroke(u: f32) -> f32 {
    (u * 0.13).max(1.4)
}

/// Clignotement du curseur, comme dans un champ de texte.
const BLINK: Cycle =
    Cycle { period: 1.1, phase: 0.0, stops: &[(0.0, 1.0), (0.5, 1.0), (0.56, 0.15), (0.94, 0.15), (1.0, 1.0)], still: 1.0, fps: 20.0 };

pub struct Line<'a> {
    pub state: SystemState,
    /// Texte reconnu jusqu'ici (remplace le précédent, jamais concaténé).
    pub preview: &'a str,
    pub wave: &'a Wave,
    pub width: f32,
    /// Un interligne de la réglure, en points.
    pub unit: f32,
    /// Nombre de lignes fortes offertes à l'écriture.
    pub lines: usize,
    pub t: Theme,
    /// Barre de niveau à la place des boucles (réglage « Barre »).
    pub meter_bar: bool,
}

/// Ce qui est écrit, et si c'est du texte dicté (encre) ou un état (crayon).
pub fn words<'a>(state: SystemState, preview: &'a str, voice: bool) -> (&'a str, bool) {
    match state {
        SystemState::Recording | SystemState::Transcribing if !preview.is_empty() => (preview, true),
        SystemState::Recording if voice => ("", true),
        SystemState::Recording => ("Je t'écoute.", false),
        SystemState::Transcribing => ("J'écris…", false),
        SystemState::Session => ("Une session est en cours.", false),
        SystemState::Paused => ("En pause.", false),
        SystemState::Idle => ("Prêt. Parle quand tu veux.", false),
    }
}

/// Les derniers mots entiers d'un long texte.
fn tail(s: &str, max: usize) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut n = 0;
    for w in s.split_whitespace().rev() {
        n += w.chars().count() + 1;
        if n > max && !out.is_empty() {
            break;
        }
        out.push(w);
    }
    out.reverse();
    let t = out.join(" ");
    let long = t.chars().count();
    if long > max { t.chars().skip(long - max).collect() } else { t }
}

fn caret(l: &Line) -> El {
    let c = el().a11y_hidden().size((l.unit / 5.0).max(1.5), l.unit * 1.9).radius(1.0).fill(if l.state == SystemState::Paused { l.t.muted } else { l.t.accent });
    if matches!(l.state, SystemState::Recording | SystemState::Transcribing) { c } else { c.cycle(BLINK) }
}

/// Le texte dicté, posé sur la réglure, suivi des boucles pas encore lues.
pub fn write(l: &Line) -> El {
    write_on(l, l.unit * 4.0)
}

/// La même, avec sa hauteur de ligne : 4 interlignes sur la réglure, moins
/// là où il n'y a pas de lignes à suivre.
pub fn write_on(l: &Line, height: f32) -> El {
    let font = theme::hand(l.unit / theme::X_HEIGHT, height);
    let listening = l.state == SystemState::Recording;
    let one = l.lines == 1;
    // Largeur moyenne d'un signe : une demi-hauteur de police.
    let fits = (l.width / (font.size * 0.52)) as usize * l.lines;
    let room = match (one, l.preview.is_empty()) {
        // De quoi remplir la ligne et sortir par la gauche.
        (true, true) => (l.width / (l.unit * if l.t.ruled() { LOOP } else { PITCH * STEPS as f32 })) as usize + 1,
        (true, false) => fits / 3,
        _ => fits / 2,
    };
    let voice = if listening && !l.meter_bar { l.wave.words(room) } else { Vec::new() };
    // Trois traits prennent plus de place qu'une boucle.
    let wide = if l.t.ruled() { 1.0 } else { PITCH * STEPS as f32 / LOOP };
    let drawn = (voice.iter().map(|w| w.len() + 1).sum::<usize>() as f32 * wide) as usize;
    let (said, spoken) = words(l.state, l.preview, drawn > 0);
    let most = if one { fits * 3 / 2 } else { fits.saturating_sub(drawn + 2 * l.lines).max(8) };
    let mut said = tail(said, most);
    let full = said.chars().count() + drawn + 2 * l.lines >= fits;
    if !said.is_empty() {
        said.push(' ');
    }
    let color = if spoken { l.t.ink } else { l.t.muted };
    let mut boxes: Vec<(f32, f32, El)> = voice.iter().map(|w| loops(w, l.unit, stroke(l.unit), l.t.accent)).collect();
    if listening && l.meter_bar {
        boxes.push((l.unit * 9.0, l.unit, col().size(l.unit * 9.0, l.unit).center_y().child(meter(l.wave, l.unit * 8.0, &l.t))));
    }
    boxes.push((l.unit * 0.5, l.unit * 1.9, el().size(l.unit * 0.5, l.unit * 1.9).child(caret(l).key("nib"))));
    let page = row().key("written").w_full().h(font.line_px() * l.lines as f32);
    if one {
        // Trop long, ce qui est ancien sort par la gauche, et s'efface dans la
        // marge : un texte court, lui, ne passe jamais sous le fondu.
        let base = theme::baseline(&font);
        let fade = l.unit * 1.2;
        return page.child(
            row().key("strip").pin(Some(-fade), Some(0.0), Some(0.0), Some(0.0)).pl(fade).justify_end().clip_fade_x_edges(fade, 0.0).child(
                row()
                    .key("run")
                    .h_full()
                    .min_w_frac(1.0)
                    .child(text(said).key("said").font(font).color(color))
                    .children(boxes.into_iter().enumerate().map(|(i, (_, h, e))| e.key(format!("v{i}")).mt(base - h).mr(l.unit * 0.3))),
            ),
        );
    }
    let at = said.len();
    let said = boxes.into_iter().enumerate().fold(text(said).key("said").w_full().font(font).color(color).wrap(), |t, (i, (w, h, e))| {
        t.inline(at, InlineBox::new(w + l.unit * 0.3, h).baseline(h), e.key(format!("v{i}")))
    });
    let page = page.clip_y();
    if full { page.items_end() } else { page }.child(said)
}

/// Réglure Seyès : une ligne forte tous les 4 interlignes, un trait vertical
/// tous les 4 interlignes aussi. `base` : ordonnée d'une ligne forte.
pub fn ruling(t: Theme, unit: f32, base: f32, squares: bool) -> El {
    if !t.ruled() {
        return el().key("ruling");
    }
    el().key("ruling").a11y_hidden().absolute(0.0, 0.0).w_full().h_full().shape_with(move |[w, h], scale| {
        let px = 1.0 / scale.max(1.0);
        let snap = |v: f32| (v * scale).round() / scale.max(1.0);
        let first = -(base / unit).ceil() as i32;
        let last = ((h - base) / unit + 0.05).floor() as i32;
        let mut s = Shape::new();
        let lines = |strong: bool| (first..=last).filter(move |i| (i % 4 == 0) == strong);
        for i in lines(false) {
            s = s.rect([0.0, snap(base + i as f32 * unit), w, px], t.fine);
        }
        if squares {
            for i in 1..=(w / (unit * 4.0)) as i32 {
                s = s.rect([snap(i as f32 * unit * 4.0), 0.0, px, h], t.fine);
            }
        }
        for i in lines(true) {
            s = s.rect([0.0, snap(base + i as f32 * unit), w, px * 2.0], t.line);
        }
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_replaces_and_only_its_tail_shows() {
        assert_eq!(words(SystemState::Recording, "bonjour à tous", true).0, "bonjour à tous");
        assert_eq!(words(SystemState::Recording, "", false).0, "Je t'écoute.");
        assert_eq!(words(SystemState::Recording, "", true).0, "");
        let long = "mot ".repeat(200);
        let t = tail(&long, 160);
        assert!(t.chars().count() <= 160 && t.starts_with("mot") && t.ends_with("mot"));
        assert_eq!(tail("une\n deux", 160), "une deux");
        assert_eq!(tail(&"x".repeat(300), 50).len(), 50);
    }

    #[test]
    fn syllables_write_and_silence_lifts_the_pen() {
        let w = Wave::default();
        let say = |rms: f32, n: usize| (0..n * STEPS).filter(|_| w.push(rms)).count();
        assert_eq!(say(0.0, 4), 0, "le silence n'écrit rien");
        assert_eq!(say(0.08, 3), 3);
        assert_eq!(say(0.0, 5), 1, "un seul espace par silence");
        assert_eq!(say(0.02, 2), 2);
        let drawn = w.words(100);
        assert_eq!(drawn.iter().map(Vec::len).collect::<Vec<_>>(), [3, 2]);
        assert!(drawn[0][0].peak > drawn[1][0].peak, "plus fort, plus haut");
        for _ in 0..20 {
            say(0.08, 1);
        }
        w.read();
        assert_eq!(w.words(100).concat().len(), LATE);
        w.rest();
        assert!(w.is_flat());
        assert!(w.margin().is_empty() && w.recent.iter().all(|l| l.get() == FLOOR));
        assert_eq!(Wave::height(1.0), 1.0);
    }

    #[test]
    fn the_wave_is_what_the_mic_measured() {
        let w = Wave::default();
        for rms in [0.09, 0.03, 0.0] {
            w.push(rms);
        }
        let s = w.words(1)[0][0];
        assert!(s.steps[0] > s.steps[1] && s.steps[2] == 0.0 && s.peak == s.steps[0], "{:?}", s.steps);
        // En direct : maintenant d'abord, puis de plus en plus ancien.
        let live = w.recent.each_ref().map(Live::get);
        assert!(live[0] == FLOOR && live[1] > live[0] && live[2] > live[1] && live[3] == FLOOR, "{live:?}");
    }

    #[test]
    fn in_the_margin_the_pen_goes_back_to_the_left() {
        let w = Wave::default();
        let written = |n: usize| {
            (0..n * STEPS).for_each(|_| _ = w.push(0.08));
            w.margin().concat().len()
        };
        assert_eq!([written(0), written(1), written(3), written(1)], [0, 1, IN_MARGIN, 1]);
        // Un aperçu efface les boucles lues, pas ce que la marge montre.
        written(1);
        w.read();
        assert_eq!(w.margin().concat().len(), 2);
    }
}
