//! Cadre de la fenêtre : navigation, page courante, messages.

use rune::{Cursor, Cx, El, Icon, LiveRegion, TextStyle, Transition, Tx, col, el, row, text};
use rune_kit::ButtonVariant;

use super::kit::{Look, button, glyph};
use super::theme::{self, Theme};
use super::{Confirm, Page, Ui, history, home, icons, models, sessions, settings, welcome};
use crate::state::SystemState;

const PAGES: [(Page, &str, &Icon); 5] = [
    (Page::Home, "Dictée", &icons::HOME),
    (Page::History, "Historique", &icons::HISTORY),
    (Page::Sessions, "Sessions", &icons::SESSIONS),
    (Page::Models, "Modèles", &icons::MODELS),
    (Page::Settings, "Réglages", &icons::SETTINGS),
];
const WIDE: f32 = 224.0;
const SLIM: f32 = 80.0;

pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    theme::wear(theme::Style::from_id(&s.s.look));
    let t = Theme::new(s.dark(cx.system_dark()), &s.s.accent);
    let slim = cx.window_width() < 860.0;
    let nav = if slim { SLIM } else { WIDE };
    let l = Look { k: t.kit(), width: cx.window_width() - nav - t.gutter, t };
    // La barre de titre du Mac est transparente : les boutons rouges, jaunes
    // et verts flottent sur la navigation.
    let top = if cfg!(target_os = "macos") { 44.0 } else { 16.0 };
    let mut layer = Vec::new();
    if s.welcome.is_some() {
        let page = welcome::view(s, &l, nav, cx.window_height(), &mut layer);
        layer.extend(s.toast.as_ref().map(|m| toast(&l, m)));
        return rune_kit::root(col().key("app").w_full().h_full().fill(if t.gutter > 0.0 { t.rail } else { t.page }).child(page).children(t.ruled().then(|| welcome::margin(&l, nav))), layer);
    }
    let page = match s.page {
        Page::Home => home::view(s, &l, &mut layer),
        Page::History => history::view(s, &l),
        Page::Sessions => sessions::view(s, &l),
        Page::Models => models::view(s, &l),
        Page::Settings => settings::view(s, &l, &mut layer),
    };
    layer.extend(s.confirm.map(|c| confirm(&l, c)));
    layer.extend(s.toast.as_ref().map(|m| toast(&l, m)));
    rune_kit::root(
        row()
            .key("app")
            .w_full()
            .h_full()
            .fill(if t.gutter > 0.0 { t.rail } else { t.page })
            .child(sidebar(s, &l, nav, slim, top))
            .child(sheet(&t, col().key("content").grow(1.0).min_w(0.0)).child(page)),
        layer,
    )
}

/// La page : jusqu'aux bords de la fenêtre, ou en panneau sur le fond.
fn sheet(t: &Theme, e: El) -> El {
    if t.gutter == 0.0 {
        return e.h_full();
    }
    e.my(t.gutter).mr(t.gutter).fill(t.page).radius(t.radius + 2.0).border(t.edge, t.line).clip_rounded(t.radius + 2.0)
}

/// La navigation : le nom, les pages, puis le modèle et l'état. Dans le
/// cahier c'est la marge, séparée par le trait rouge.
fn sidebar(s: &Ui, l: &Look, w: f32, slim: bool, top: f32) -> El {
    let t = &l.t;
    let item = |(page, name, ic): (Page, &'static str, &'static Icon)| {
        let on = s.page == page;
        let ink = if on { t.ink } else { t.muted };
        let mut r = row()
            .key(name)
            .role("tab")
            .label(name)
            .checked(on)
            .w_full()
            .h(36.0)
            .gap(11.0)
            .center_y()
            .radius(t.round)
            .cursor(Cursor::Pointer)
            .focus_ring(2.0, -2.0, t.accent)
            .focusable(true)
            .on_press(move |s: &mut Ui| s.go(page))
            .child(glyph(ic, 19.0, if on { t.accent } else { ink }))
            .help(if slim { name } else { "" });
        r = if slim { r.justify_center() } else { r.px(11.0) };
        r = if on && !t.ruled() { r.fill(t.picked()) } else { r.hover(t.hover) };
        r.children((!slim).then(|| text(name).key("name").font(if on { theme::strong() } else { theme::label() }).color(ink)))
            .children((on && t.ruled()).then(|| el().key("mark").absolute(w - 21.0, 16.5).size(18.0, 3.0).radius(1.5).fill(t.accent).paint_order(2)))
    };
    col()
        .key("nav")
        .w(w)
        .h_full()
        .px(12.0)
        .pt(top)
        .pb(12.0)
        .gap(2.0)
        .fill(t.rail)
        .window_drag()
        .paint_order(1)
        .children((t.gutter == 0.0).then(|| el().key("margin").absolute(w - if t.ruled() { 1.0 } else { t.edge }, 0.0).w(if t.ruled() { 2.0 } else { t.edge }).h_full().fill(if t.ruled() { t.margin } else { t.line })))
        .children((!slim).then(|| {
            let name = text("Flash STT").key("name");
            let name = if t.ruled() { name.font(theme::hand(18.0, 44.0)).color(t.accent) } else { name.font(theme::strong()).color(t.ink) };
            row().key("brand").h(44.0).px(11.0).mb(6.0).center_y().child(name)
        }))
        .children(PAGES.into_iter().map(item))
        .child(el().key("push").grow(1.0))
        .child(status(s, l, slim))
        .children((!slim).then(|| signature(l, w)).flatten())
}

/// La signature de Net, en bas de la navigation : un filet, la version, quitter,
/// et avec quoi l'app est faite. `w` : largeur de la navigation.
pub fn signature(l: &Look, w: f32) -> Option<El> {
    let t = &l.t;
    (t.gutter > 0.0).then(|| {
        let small = |key: &'static str, words: &str| text(words).key(key).font(theme::small()).color(t.muted);
        let quit = row()
            .key("quit")
            .role("button")
            .label("Quitter Flash STT")
            .help("Flash STT s'arrête, le raccourci aussi")
            .px(6.0)
            .py(3.0)
            .radius(t.round)
            .cursor(Cursor::Pointer)
            .hover(t.hover)
            .focus_ring(2.0, 0.0, t.accent)
            .focusable(true)
            .on_press(|_: &mut Ui, tx: &mut Tx| tx.quit())
            .child(small("t", "Quitter"));
        col()
            .key("signature")
            .w_full()
            .pt(17.0)
            .child(el().key("rule").absolute(-12.0, 8.0).size(w, t.edge).fill(t.line))
            .child(row().key("top").w_full().pl(11.0).pr(5.0).center_y().justify_between().child(small("version", concat!("v", env!("CARGO_PKG_VERSION")))).child(quit))
            .child(row().key("made").pl(11.0).pt(3.0).gap(4.0).child(small("with", "Fait avec")).child(small("rune", "Rune").font(TextStyle { weight: 600.0, ..theme::small() })))
    })
}

/// État du système, toujours visible, avec le modèle actif et le bouton pour
/// suspendre.
fn status(s: &Ui, l: &Look, slim: bool) -> El {
    let t = &l.t;
    let (name, color) = match s.state {
        SystemState::Recording => ("Écoute", t.accent),
        SystemState::Transcribing => ("Écrit", t.accent),
        SystemState::Session => ("Session", t.accent),
        SystemState::Paused => ("En pause", t.muted),
        SystemState::Idle if !s.model_ready() => ("Sans modèle", t.danger),
        SystemState::Idle => ("Prêt", t.accent),
    };
    let paused = s.state == SystemState::Paused;
    let dot = el().key("dot").size(8.0, 8.0).radius(4.0).border(1.5, color).fill(if paused { color.alpha(0.0) } else { color });
    let action = if paused { "Réactiver" } else { "Suspendre" };
    let toggle = |s: &mut Ui, _: &mut Tx| {
        if let Some(c) = &s.ctl {
            c.toggle_pause();
        }
    };
    if slim {
        return row()
            .key("status")
            .role("button")
            .label(format!("{name}. {action}"))
            .w_full()
            .h(38.0)
            .center()
            .radius(t.round)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .focus_ring(2.0, 1.0, t.accent)
            .help(action)
            .focusable(true)
            .on_press(toggle)
            .child(dot);
    }
    let ready = s.model_ready();
    let model = if ready { s.model_name(&s.s.model_name) } else { "Aucun modèle".into() };
    row()
        .key("status")
        .w_full()
        .pl(11.0)
        .pr(2.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .child(dot)
        .child(
            col()
                .key("lines")
                .grow(1.0)
                .min_w(0.0)
                .child(text(name).key("state").live_region(LiveRegion::Polite).font(theme::label()).color(t.ink))
                .child(text(model).key("model").font(theme::small()).color(t.muted).truncate().w_full()),
        )
        .children(ready.then(|| super::kit::icon_button(l, "suspend", if paused { &icons::PLAY } else { &icons::PAUSE }, action, toggle)))
}

fn toast(l: &Look, m: &super::Toast) -> El {
    let t = &l.t;
    row().key("toast-area").pin(Some(16.0), None, Some(16.0), Some(24.0)).justify_center().child(
        row()
            .key("toast")
            .max_w(560.0)
            .px(18.0)
            .py(12.0)
            .gap(10.0)
            .center_y()
            .radius(t.radius)
            .fill(t.ink)
            .shadow(4.0, 16.0, rune::Color::BLACK.alpha(0.25))
            .live_region(if m.bad { LiveRegion::Assertive } else { LiveRegion::Polite })
            .transition(Transition::scale(0.97))
            .child(el().key("mark").size(3.0, 18.0).radius(2.0).fill(if m.bad { t.margin } else { t.page }))
            .child(text(m.text.clone()).key("message").font(theme::body()).color(t.page).wrap().shrink())
            .children(m.bad.then(|| {
                row()
                    .key("close")
                    .role("button")
                    .label("Fermer")
                    .size(24.0, 24.0)
                    .center()
                    .radius(6.0)
                    .cursor(Cursor::Pointer)
                    .hover(t.page.alpha(0.15))
                    .focusable(true)
                    .on_press(|s: &mut Ui| s.toast = None)
                    .child(glyph(&icons::CLOSE, 16.0, t.page))
            })),
    )
}

fn confirm(l: &Look, c: Confirm) -> El {
    let t = &l.t;
    let (title, body, action) = match c {
        Confirm::ClearHistory => ("Effacer tout l'historique ?", "Toutes tes dictées enregistrées seront supprimées. C'est définitif.", "Tout effacer"),
        Confirm::ClearCollect => ("Supprimer les enregistrements ?", "L'audio et les textes collectés seront supprimés. C'est définitif.", "Tout supprimer"),
        Confirm::Reset => ("Réinitialiser les réglages ?", "Tous les réglages reviennent à leur valeur de départ. Tes modèles et ton historique sont gardés.", "Réinitialiser"),
    };
    row()
        .key("confirm")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(rune::Color::BLACK.alpha(if t.dark { 0.55 } else { 0.35 }))
        .modal(true, |s: &mut Ui| s.confirm = None)
        .child(
            col()
                .key("dialog")
                .role("dialog")
                .label(title)
                .w(400.0)
                .px(24.0).py(24.0)
                .gap(8.0)
                .radius(t.radius)
                .fill(t.page)
                .border(1.0, t.line)
                .shadow(16.0, 48.0, rune::Color::BLACK.alpha(0.3))
                .transition(Transition::scale(0.97))
                .child(text(title).key("title").font(if t.ruled() { theme::hand(19.0, 40.0) } else { theme::heading() }).color(t.ink).wrap())
                .child(text(body).key("body").font(theme::body()).color(t.muted).wrap())
                .child(
                    row()
                        .key("buttons")
                        .pt(12.0)
                        .gap(8.0)
                        .justify_end()
                        .child(button(&l.k, "no", "Annuler", ButtonVariant::Ghost, |s, _| s.confirm = None).autofocus())
                        .child(button(&l.k, "yes", action, ButtonVariant::Danger, move |s, _| s.confirmed(c))),
                ),
        )
}

impl Ui {
    fn confirmed(&mut self, c: Confirm) {
        self.confirm = None;
        let Some(ctl) = self.ctl.clone() else { return };
        match c {
            Confirm::ClearHistory => {
                let r = ctl.history_clear();
                if self.try_or_say(r).is_some() {
                    self.say("Historique effacé");
                }
                self.refresh_history();
            }
            Confirm::ClearCollect => {
                let r = ctl.collect_clear();
                self.try_or_say(r);
                self.collect = ctl.collect_stats();
            }
            Confirm::Reset => {
                // L'identifiant de contributeur suit les fichiers collectés.
                let id = self.s.collect_contributor.clone();
                if self.save(|s| *s = crate::settings::Settings { collect_contributor: id, welcomed: true, ..Default::default() }) {
                    self.say("Réglages réinitialisés");
                }
            }
        }
    }
}
