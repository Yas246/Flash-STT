//! Le choix de l'apparence : trois aperçus dessinés avec les vraies pièces de
//! l'app. Servi par l'introduction et par Réglages > Apparence.

use rune::{Cursor, El, Tx, col, el, row, text};
use rune_kit::SegmentedControl;

use super::kit::{Look, MEASURE, glyph, keycaps, pad, panel};
use super::stage::{Line, Wave, ruling, write};
use super::theme::{self, Style, Theme};
use super::{Ui, icons};
use crate::state::SystemState;

const GAP: f32 = 16.0;

fn words(style: Style) -> &'static str {
    match style {
        Style::Net => "Sobre et discret, comme un outil de tous les jours. Ta voix allume des points.",
        Style::Cahier => "Une page d'écolier, écrite à la main. Ta voix fait des boucles.",
        Style::Contraste => "Plus grand, en noir et blanc. Facile à lire de loin.",
    }
}

/// Largeur d'un aperçu quand les trois tiennent côte à côte.
fn third(room: f32) -> f32 {
    ((room - GAP * 2.0) / 3.0).floor()
}
fn room(l: &Look) -> f32 {
    (l.width - pad(l) * 2.0).min(MEASURE)
}
/// Largeur prise par `picker`, pour aligner ce qui va dessous.
pub fn width(l: &Look) -> f32 {
    third(room(l)) * 3.0 + GAP * 2.0
}

/// Bloc pleine largeur, posé dans une page de largeur `l.width` avec les
/// marges `pad` : trois colonnes, ou trois rangées quand c'est étroit.
pub fn picker(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let now = Style::from_id(&s.s.look);
    let room = room(l);
    let wide = room >= 480.0;
    let (w, h) = if wide {
        let w = third(room);
        (w, (w * 0.76).clamp(150.0, 184.0).round())
    } else {
        (212.0, 112.0)
    };
    let all = if wide { row().gap(GAP) } else { col().gap(12.0) };
    all.key("looks").role("radiogroup").label("Apparence").focus_group().w_full().children(Style::ALL.map(|style| {
        let on = style == now;
        let name = row()
            .key("name")
            .gap(8.0)
            .center_y()
            .child(
                el().key("mark")
                    .size(16.0, 16.0)
                    .radius(8.0)
                    .center()
                    .border(1.5, if on { t.accent } else { t.muted })
                    .children(on.then(|| el().key("dot").size(8.0, 8.0).radius(4.0).fill(t.accent))),
            )
            .child(text(style.name()).key("t").font(theme::strong()).color(t.ink));
        let about = col()
            .key("about")
            .min_w(0.0)
            .gap(2.0)
            .child(name)
            .child(text(words(style)).key("words").font(theme::small()).color(t.muted).wrap());
        // Même épaisseur choisi ou non : rien ne bouge quand on change.
        let picture = el()
            .key("picture")
            .a11y_hidden()
            .size(w, h)
            .radius(t.radius)
            .border(2.0, if on { t.accent } else { t.line })
            .hover_border(if on { t.accent } else { t.muted })
            .child(el().key("in").absolute(2.0, 2.0).size(w - 4.0, h - 4.0).radius((t.radius - 2.0).max(1.0)).clip_rounded((t.radius - 2.0).max(1.0)).child(preview(s, t.dark, style, w - 4.0, h - 4.0)));
        let card = if wide { col().w(w).gap(12.0) } else { row().w_full().gap(18.0).center_y() };
        card.key(style.id())
            .role("radio")
            .label(style.name())
            .description(words(style))
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .radius(t.radius)
            .cursor(Cursor::Pointer)
            .focus_ring(2.0, 4.0, t.accent)
            .on_press(move |s: &mut Ui| {
                s.save(|x| x.look = style.id().into());
            })
            .child(picture)
            .child(if wide { about.w_full() } else { about.grow(1.0) })
    }))
}

/// Clair, sombre, ou comme le système.
pub fn lighting(s: &Ui, l: &Look) -> El {
    let ids = ["system", "light", "dark"];
    SegmentedControl::new(&["Système", "Clair", "Sombre"], ids.iter().position(|t| *t == s.s.theme))
        .label("Thème")
        .on_pick(move |s: &mut Ui, i: usize, _: &mut Tx| {
            s.save(|x| x.theme = ids[i].into());
        })
        .build(&l.k)
        .key("theme")
}

/// La page Dictée en petit, dans l'apparence `style` : la ligne où ta voix
/// s'écrit, le bouton, le raccourci, une dictée passée.
fn preview(s: &Ui, dark: bool, style: Style, w: f32, h: f32) -> El {
    theme::wearing(style, || {
        let t = Theme::new(dark, &s.s.accent);
        let l = Look { k: t.kit(), width: w, t };
        const RAIL: f32 = 30.0;
        const PAD: f32 = 12.0;
        let inner = w - RAIL - PAD * 2.0 - Theme::new(dark, &s.s.accent).gutter * 0.6;
        let small = inner < 140.0;
        let u = if small { 7.5 } else { 8.5 };
        let font = theme::hand(u / theme::X_HEIGHT, u * 4.0);
        let day = theme::hand(u * 1.6, u * 4.0);
        let base = theme::baseline(&font);
        let rail = col()
            .key("rail")
            .w(RAIL)
            .h_full()
            .pt(12.0)
            .gap(12.0)
            .items_center()
            .fill(t.rail)
            .children([&icons::HOME, &icons::HISTORY, &icons::MODELS, &icons::SETTINGS].into_iter().enumerate().map(|(i, ic)| {
                row().key(i.to_string()).child(glyph(ic, 14.0, if i == 0 { t.accent } else { t.muted }))
            }));
        let line = Line { state: SystemState::Recording, preview: if small { "Salut" } else { "On se voit" }, wave: &Wave::sample(if small { 4 } else { 8 }), width: inner, unit: u, lines: 1, t, meter_bar: false };
        let sheet = el()
            .key("sheet")
            .w_full()
            .h(u * 4.0 + base + u * 2.0)
            .child(ruling(t, u, base, true))
            .child(row().key("day").absolute(PAD, base - theme::baseline(&day)).child(text("Samedi 26").key("t").font(day).color(t.muted)))
            .child(row().key("line").absolute(PAD, u * 4.0).w(inner).child(write(&line)));
        let acts = row()
            .key("acts")
            .px(PAD)
            .gap(10.0)
            .center_y()
            .child(row().key("go").h(26.0).px(11.0).center().radius(t.round).fill(t.primary).child(text("Dicter").key("t").font(theme::small()).color(t.on_primary)))
            .children((!small).then(|| keycaps(&s.s.hotkey, t.ink, t.line, t.page).key("caps")));
        let past = |key: &'static str, words: &str| {
            row().key(key).w_full().px(if t.ruled() { 0.0 } else { 10.0 }).py(7.0).child(text(words).key("t").font(theme::small()).color(t.ink).truncate().w_full())
        };
        let list = col().key("list").w_full().px(PAD).pt(12.0).child(
            panel(&l)
                .key("rows")
                .child(past("a", if small { "Réunion" } else { "Livraison à 14 h." }))
                .child(el().key("rule").w_full().h(1.0).fill(t.line))
                .child(past("b", "Rappeler Kossi.")),
        );
        let g = t.gutter * 0.6;
        let mut page = col().key("page").grow(1.0).min_w(0.0).child(sheet).child(acts).child(list);
        if g > 0.0 {
            page = page.h(h - g).mt(g).mr(g).fill(t.page).radius(t.round).border(1.0, t.line).clip_rounded(t.round);
        }
        let edge = if t.ruled() { 1.5 } else { t.edge };
        row()
            .key("mini")
            .size(w, h)
            .fill(if g > 0.0 { t.rail } else { t.page })
            .child(rail)
            .children((g == 0.0).then(|| el().key("margin").w(edge).h_full().fill(if t.ruled() { t.margin } else { t.line })))
            .child(page)
    })
}
