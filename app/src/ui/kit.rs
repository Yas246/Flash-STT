//! Petites pièces communes aux pages : groupes de réglages, touches, boutons.

use rune::{Color, Cursor, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Select, SelectOption, Slider, Switch};

use super::Ui;
use super::theme::{self, Theme};

/// Ce dont chaque vue a besoin pour se dessiner.
pub struct Look {
    pub t: Theme,
    pub k: Kit,
    /// Largeur utile de la page.
    pub width: f32,
}

/// Largeur de lecture : au-delà, l'œil perd la ligne.
pub const MEASURE: f32 = 880.0;

/// Une page : un en-tête fixe, puis des parties qui défilent.
pub fn page(l: &Look, name: &'static str, title: &str, sub: &str, body: Vec<El>) -> El {
    page_with(l, name, title, sub, Vec::new(), body)
}

/// La même, avec les actions de la page à droite du titre.
pub fn page_with(l: &Look, name: &'static str, title: &str, sub: &str, actions: Vec<El>, body: Vec<El>) -> El {
    let inside = col()
        .key("scroll")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(rune::ScrollSpec::default())
        .child(col().key("page").w_full().max_w(MEASURE + pad(l) * 2.0).px(pad(l)).pt(24.0).pb(40.0).gap(28.0).children(body));
    framed(l, name, title, sub, actions, inside, MEASURE)
}

/// En-tête fixe, et `body` qui remplit le reste : pour une page qui gère
/// elle-même son défilement (liste et détail côte à côte).
pub fn frame(l: &Look, name: &'static str, title: &str, sub: &str, actions: Vec<El>, body: El) -> El {
    framed(l, name, title, sub, actions, body, f32::INFINITY)
}

/// `measure` : largeur du contenu, pour que les actions restent à son bord.
pub fn framed(l: &Look, name: &'static str, title: &str, sub: &str, actions: Vec<El>, body: El, measure: f32) -> El {
    let t = &l.t;
    let head = row()
        .key("inside")
        .w_full()
        .max_w((l.width - pad(l) * 2.0).min(measure))
        .gap(20.0)
        .center_y()
        .child(
            col()
                .key("name")
                .grow(1.0)
                .min_w(0.0)
                .gap(if t.ruled() { 8.0 } else { 2.0 })
                .child(ruled_title(l, title))
                .children((!sub.is_empty()).then(|| text(sub).key("sub").font(theme::small()).color(t.muted).wrap().max_w(620.0))),
        )
        .children((!actions.is_empty()).then(|| row().key("actions").gap(8.0).center_y().children(actions)));
    let bar = row()
        .key("head")
        .window_drag()
        .w_full()
        .px(pad(l))
        .pt(if cfg!(target_os = "macos") { 24.0 } else { 16.0 })
        .pb(16.0)
        .border_sides([0.0, 0.0, if t.ruled() { 0.0 } else { t.edge }, 0.0], t.line)
        .child(head);
    col().key(name).grow(1.0).min_h(0.0).w_full().child(bar).child(body)
}

/// Liste à gauche, détail à droite. En fenêtre étroite, seulement l'un des
/// deux : le détail s'il y en a un d'ouvert.
pub fn split(l: &Look, list: El, detail: Option<El>, nothing: El) -> El {
    let side = (l.width * 0.42).clamp(280.0, 400.0);
    let all = row().key("split").grow(1.0).min_h(0.0).w_full();
    if !wide(l) {
        return all.child(detail.unwrap_or(list).grow(1.0).min_w(0.0).h_full());
    }
    all.child(list.w(side).h_full())
        .child(el().key("between").w(l.t.edge).h_full().fill(l.t.line))
        .child(detail.unwrap_or(nothing).grow(1.0).min_w(0.0).h_full())
}

/// Assez de place pour deux colonnes ?
pub fn wide(l: &Look) -> bool {
    l.width >= 760.0
}

pub fn pad(l: &Look) -> f32 {
    if l.width < 700.0 { 24.0 } else { 32.0 }
}

/// Le titre d'une page. Dans le cahier : écrit à la main, souligné en rouge.
pub fn ruled_title(l: &Look, title: &str) -> El {
    let name = text(title).key("title").role("heading").level(1).font(theme::title()).color(l.t.ink);
    if !l.t.ruled() {
        return row().key("title-row").child(name);
    }
    row().key("title-row").child(col().key("ruled").child(name).child(el().key("ruler").w_full().h(2.0).mt(-3.0).fill(l.t.margin)))
}

/// Des rangées dans une carte ; dans le cahier, posées à même la page entre
/// deux lignes fortes. Chaque rangée met sa marge avec `l.t.inset`.
pub fn panel(l: &Look) -> El {
    let t = &l.t;
    if t.ruled() {
        return col().w_full().border_sides([1.0, 0.0, 1.0, 0.0], t.line);
    }
    col().w_full().radius(t.radius).clip_rounded(t.radius).fill(t.surface).border(t.edge, t.line)
}

/// Le titre d'une partie. Dans Net il s'efface, aligné sur le texte des cartes.
pub fn part(t: &Theme, title: &str) -> El {
    let e = text(title).role("heading").level(2);
    if t.gutter > 0.0 { e.font(theme::label()).color(t.muted) } else { e.font(theme::heading()).color(t.ink) }
}
/// Le retrait de ce titre.
pub fn aside(t: &Theme) -> f32 {
    if t.gutter > 0.0 { t.inset } else { 0.0 }
}

/// Un titre de partie, avec une phrase et une action s'il en faut.
pub fn section(l: &Look, key: &'static str, title: &str, sub: &str, action: Option<El>, body: El) -> El {
    let t = &l.t;
    col()
        .key(key)
        .w_full()
        .gap(10.0)
        .child(
            row()
                .key("section-head")
                .w_full()
                .min_h(28.0)
                .gap(16.0)
                .center_y()
                .child(
                    col()
                        .key("name")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .px(aside(t))
                        .child(part(t, title).key("title"))
                        .children((!sub.is_empty()).then(|| text(sub).key("sub").font(theme::small()).color(t.muted).wrap().max_w(620.0))),
                )
                .children(action),
        )
        .child(body)
}

/// Un bouton réduit à son pictogramme, avec son nom en info-bulle.
pub fn icon_button(l: &Look, key: &'static str, i: &'static Icon, name: &str, f: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    let t = &l.t;
    row()
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .size(32.0, 32.0)
        .center()
        .radius(t.round)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .focus_ring(2.0, 0.0, t.accent)
        .focusable(true)
        .on_press(f)
        .child(glyph(i, 18.0, t.muted))
}

/// Une petite étiquette (« Actif », « Conseillé »). `strong` : à la couleur.
pub fn badge(l: &Look, key: &'static str, label: &str, strong: bool) -> El {
    let t = &l.t;
    let (fill, ink) = match (strong, t.ruled()) {
        (true, _) => (t.accent.alpha(0.14), t.accent),
        (false, true) => (t.hover, t.ink),
        (false, false) => (t.ink.alpha(0.08), t.ink),
    };
    row().key(key).px(7.0).py(1.0).radius(t.round).fill(fill).child(text(label).key("t").font(theme::small()).color(ink))
}

/// Rien à montrer : ce qui viendra ici, et le geste pour commencer.
pub fn blank(l: &Look, i: &'static Icon, title: &str, body: &str, action: Option<El>) -> El {
    let t = &l.t;
    col()
        .key("blank")
        .w_full()
        .px(24.0)
        .py(40.0)
        .gap(6.0)
        .items_center()
        .child(row().key("icon").pb(6.0).child(glyph(i, 26.0, t.muted)))
        .child(text(title).key("title").font(theme::strong()).color(t.ink).wrap().align(rune::Align::Center))
        .child(text(body).key("body").font(theme::small()).color(t.muted).wrap().max_w(380.0).align(rune::Align::Center))
        .children(action.map(|a| row().key("act").pt(12.0).child(a)))
}

/// Titre + lignes séparées par un filet, dans un même panneau.
pub fn group(l: &Look, key: &'static str, title: &str, rows: Vec<El>) -> El {
    let last = rows.len().saturating_sub(1);
    let lines = rows.into_iter().enumerate().map(|(i, r)| {
        col()
            .key(i.to_string())
            .w_full()
            .child(r)
            .children((i < last).then(|| el().key("rule").w_full().h(l.t.edge.min(1.0)).fill(l.t.line)))
    });
    col()
        .key(key)
        .w_full()
        .gap(8.0)
        .children((!title.is_empty()).then(|| part(&l.t, title).key("group").px(aside(&l.t))))
        .child(panel(l).key("rows").children(lines))
}

/// Une ligne de réglage : ce que c'est à gauche, la commande à droite.
pub fn setting(l: &Look, label: &str, desc: &str, control: El) -> El {
    row()
        .w_full()
        .px(l.t.inset)
        .py(14.0)
        .gap(24.0)
        .center_y()
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(label).key("label").font(theme::label()).color(l.t.ink).wrap())
                .children((!desc.is_empty()).then(|| text(desc).key("desc").font(theme::small()).color(l.t.muted).wrap().max_w(520.0))),
        )
        .child(control)
}

pub fn switch(l: &Look, key: &'static str, label: &str, on: bool, flip: impl Fn(&mut Ui) + 'static) -> El {
    Switch::new(on).label(label).hide_label().on_toggle(flip).build(&l.k).key(key)
}

pub fn button(k: &Kit, key: impl Into<String>, label: &str, variant: ButtonVariant, f: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    Button::new(label).variant(variant).on_press(f).build(k).key(key.into())
}

/// Le geste principal d'une page : un bouton plein, à l'encre. Il se remarque
/// par sa couleur, pas par sa taille.
pub fn ink_button(l: &Look, key: &'static str, label: &str, f: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    let t = &l.t;
    row()
        .key(key)
        .role("button")
        .label(label)
        .h(32.0)
        .px(14.0)
        .center()
        .radius(t.round)
        .fill(t.primary)
        .hover(if t.gutter > 0.0 { t.on_primary.alpha(0.14) } else { t.ink.alpha(0.18) })
        .press_scale(0.98)
        .focus_ring(2.0, 2.0, t.accent)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .on_press(f)
        .child(text(label).key("name").font(theme::strong()).color(t.on_primary))
}

pub struct Choice<'a> {
    pub key: &'static str,
    pub label: &'a str,
    pub current: &'a str,
    pub options: Vec<(String, String)>,
    pub width: f32,
}

pub fn select(k: &Kit, s: &Ui, c: Choice, layer: &mut Vec<El>, choose: fn(&mut Ui, &str, &mut Tx)) -> El {
    let key = c.key;
    Select::options(key, c.options.into_iter().map(|(id, label)| SelectOption::new(id, label)).collect::<Vec<_>>())
        .label(c.label)
        .current(Some(c.current))
        .width(c.width)
        .appearance(rune_kit::SelectAppearance::Field)
        .open(s.select == Some(key))
        .on_toggle(move |s: &mut Ui| s.select = if s.select == Some(key) { None } else { Some(key) })
        .on_close(move |s: &mut Ui| {
            if s.select == Some(key) {
                s.select = None;
            }
        })
        .on_choose(move |s: &mut Ui, id: &str, tx: &mut Tx| {
            s.select = None;
            choose(s, id, tx);
        })
        .build(k, layer)
}

pub struct Range<'a> {
    pub key: &'static str,
    pub label: &'a str,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub shown: String,
}

/// Le curseur bouge tout de suite, le réglage n'est enregistré qu'au relâché.
pub fn slider(l: &Look, r: Range, set: fn(&mut crate::settings::Settings, f32)) -> El {
    Slider::new(r.key, r.value)
        .range(r.min..=r.max)
        .step(r.step)
        .label(r.label)
        .hide_label()
        .value_text(r.shown)
        .width(200.0)
        .on_change(move |s: &mut Ui, v, committed| {
            if committed {
                s.save(|x| set(x, v));
            } else {
                set(&mut s.s, v);
            }
        })
        .build(&l.k)
}

/// Une touche par capuchon, avec les noms imprimés sur le clavier.
pub fn keycaps(combo: &str, ink: Color, line: Color, fill: Color) -> El {
    row().gap(4.0).center_y().label(combo.replace('+', " ")).children(combo.split('+').enumerate().map(|(i, k)| {
        row()
            .key(i.to_string())
            .a11y_hidden()
            .h(24.0)
            .min_w(24.0)
            .px(7.0)
            .center()
            .radius(5.0)
            .fill(fill)
            .border(1.0, line)
            .shadow(1.5, 0.0, line)
            .child(text(key_name(k)).font(theme::small()).color(ink))
    }))
}

pub fn key_name(k: &str) -> String {
    let mac = cfg!(target_os = "macos");
    match k {
        "ctrl" => "Ctrl".into(),
        "shift" => "Maj".into(),
        "alt" => if mac { "Option" } else { "Alt" }.into(),
        "super" => if mac { "Cmd" } else { "Win" }.into(),
        "space" => "Espace".into(),
        "escape" => "Échap".into(),
        "enter" => "Entrée".into(),
        "delete" => "Suppr".into(),
        "backspace" => "Retour".into(),
        "up" => "Haut".into(),
        "down" => "Bas".into(),
        "left" => "Gauche".into(),
        "right" => "Droite".into(),
        other => other.to_uppercase(),
    }
}

/// Une option parmi deux ou trois, avec son explication.
pub fn choice(l: &Look, key: &'static str, on: bool, name: &str, desc: &str, pick: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    row()
        .key(key)
        .role("radio")
        .label(name)
        .checked(on)
        .w_full()
        .px(l.t.inset)
        .py(12.0)
        .gap(14.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .hover(l.t.hover)
        .focus_ring(2.0, -2.0, l.t.accent)
        .focusable(true)
        .on_press(pick)
        .child(
            el().key("mark")
                .size(18.0, 18.0)
                .radius(9.0)
                .center()
                .border(1.5, if on { l.t.accent } else { l.t.muted })
                .children(on.then(|| el().key("dot").size(8.0, 8.0).radius(4.0).fill(l.t.accent))),
        )
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(text(name).key("name").font(theme::label()).color(l.t.ink))
                .child(text(desc).key("desc").font(theme::small()).color(l.t.muted).wrap()),
        )
}

pub fn glyph(i: &'static Icon, size: f32, color: Color) -> El {
    icon(i, size).color(color).a11y_hidden()
}

pub fn note(l: &Look, key: &'static str, message: &str) -> El {
    text(message).key(key).font(theme::small()).color(l.t.muted).wrap()
}

/// Rien à montrer : dire quoi faire.
pub fn empty(l: &Look, message: &str) -> El {
    row().key("empty").w_full().px(l.t.inset).py(26.0).child(text(message).w_full().font(theme::body()).color(l.t.muted).wrap())
}

pub fn megabytes(mb: u64) -> String {
    if mb >= 1000 { format!("{:.1} Go", mb as f32 / 1000.0).replace('.', ",") } else { format!("{mb} Mo") }
}

pub fn bytes(b: u64) -> String {
    megabytes(b / 1_000_000)
}
