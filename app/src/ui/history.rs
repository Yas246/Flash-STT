//! Historique : retrouver une dictée et la recopier. À gauche une liste
//! serrée, groupée par jour, où un clic copie ; à droite le texte entier et ce
//! qu'on peut en faire. En fenêtre étroite, l'une ou l'autre.

use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, TextHighlight, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, TextInput};
use std::ops::Range;
use std::sync::Arc;

use super::kit::{Look, blank, button, frame, glyph, icon_button, keycaps, pad, split, wide};
use super::theme;
use super::{Confirm, MACHINE, Page, Ui, dates, icons};
use crate::history::{HistoryEntry, normalize};

/// `Ui::refresh_history` n'en garde pas plus.
const SHOWN: usize = 300;

static BACK: Icon = Icon {
    name: "flash-BACK",
    view: 20.0,
    body: r#"<path d="M12 5l-5 5 5 5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub fn view(s: &Ui, l: &Look) -> El {
    let needle = normalize(s.query.text.trim());
    if s.history.is_empty() && s.query.text.trim().is_empty() {
        return frame(l, "history", "Historique", "", Vec::new(), nothing_yet(s, l));
    }
    let chosen = s.history.iter().find(|e| Some(e.id) == s.expanded);
    // Avec deux colonnes, la plus récente (ou le premier résultat) est déjà
    // ouverte : c'est presque toujours elle qu'on vient chercher.
    let open = if wide(l) { chosen.or(s.history.first()) } else { chosen };
    let body = split(l, list(s, l, open, &needle), open.map(|e| detail(s, l, e, &needle)), el().key("nothing"));
    frame(l, "history", "Historique", "", Vec::new(), body)
}

fn nothing_yet(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let all = col().key("nothing-yet").grow(1.0).min_h(0.0).w_full().center().pb(48.0);
    if !s.model_ready() {
        let go = button(&l.k, "models", "Choisir un modèle", ButtonVariant::Neutral, |s, _| s.go(Page::Models));
        return all.child(blank(l, &icons::HISTORY, "Aucune dictée pour l'instant", "Il te faut d'abord un modèle pour transcrire ta voix.", Some(go)));
    }
    let body = format!("Appuie sur ces touches dans n'importe quelle app et parle. Le texte est gardé ici, sur {MACHINE} uniquement.");
    all.child(blank(l, &icons::HISTORY, "Aucune dictée pour l'instant", &body, Some(keycaps(&s.s.hotkey, t.ink, t.line, t.page))))
}

// ---- La liste ----

fn list(s: &Ui, l: &Look, open: Option<&HistoryEntry>, needle: &str) -> El {
    let searching = !needle.is_empty();
    let roomy = wide(l);
    let mut days: Vec<(String, Vec<&HistoryEntry>)> = Vec::new();
    for e in &s.history {
        let d = dates::from_utc(&e.created_at).map_or("Sans date".into(), |d| dates::day(&d, &s.today));
        match days.last_mut() {
            Some(last) if last.0 == d => last.1.push(e),
            _ => days.push((d, vec![e])),
        }
    }
    let entries = days.into_iter().map(|(day, entries)| {
        col()
            .key(format!("day-{day}"))
            .w_full()
            .child(
                row()
                    .key("day")
                    .sticky_top(0.0)
                    .w_full()
                    .px(pad(l))
                    .pt(12.0)
                    .pb(5.0)
                    .fill(l.t.page)
                    .child(text(day).key("name").role("heading").level(2).font(theme::label()).color(l.t.ink)),
            )
            .children(entries.into_iter().map(|e| line(s, l, e, roomy && open.is_some_and(|o| o.id == e.id), needle)))
    });
    let mut rows = col()
        .key("rows")
        .role("listbox")
        .label("Dictées")
        .focus_group()
        .focus_group_wrap(false)
        .focus_group_memory(true)
        .w_full()
        .children(entries);
    // Deux colonnes : les flèches ouvrent en passant. Une seule : Entrée ouvre.
    if roomy {
        rows = rows.focus_follows();
    }
    let more = (s.history.len() >= SHOWN).then(|| {
        let hint = if searching { "Précise ta recherche pour voir les autres." } else { "Plus ancien ? La recherche parcourt tout l'historique." };
        text(hint).key("more").font(theme::small()).color(l.t.muted).wrap().px(pad(l)).py(16.0)
    });
    let inside = if s.history.is_empty() {
        let clear = button(&l.k, "all", "Effacer la recherche", ButtonVariant::Neutral, |s, tx| s.clear_search(tx));
        col().key("none").grow(1.0).w_full().child(blank(l, &icons::SEARCH, "Aucun résultat", "Aucune dictée ne contient ces mots.", Some(clear)))
    } else {
        col().key("scroll").grow(1.0).min_h(0.0).w_full().scroll(ScrollSpec::default()).child(rows).children(more)
    };
    col().key("list").h_full().child(search(s, l, open)).child(inside).children((!s.history.is_empty()).then(|| foot(s, l, searching)))
}

fn search(s: &Ui, l: &Look, open: Option<&HistoryEntry>) -> El {
    let target = open.or(s.history.first()).map(|e| e.id);
    let mut field = TextInput::new(&s.query)
        .label("Rechercher dans l'historique")
        .placeholder("Rechercher")
        .leading_icon(&icons::SEARCH)
        .large()
        .width(None)
        .text_style(theme::body())
        .on_edit(|s: &mut Ui| &mut s.query)
        .on_change(|s: &mut Ui, _: &mut Tx| {
            s.refresh_history();
            // Une nouvelle recherche montre son premier résultat.
            s.expanded = None;
        })
        .on_key_preview(move |s: &mut Ui, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            // De la recherche à la liste, sans la souris.
            Key::Down | Key::Enter => {
                let Some(id) = target else { return false };
                tx.focus(row_key(id), true);
                true
            }
            Key::Escape if !s.query.text.is_empty() => {
                s.clear_search(tx);
                true
            }
            _ => false,
        });
    if !s.query.text.is_empty() {
        field = field.clear_button().clear_button_label("Effacer la recherche").on_action(|s: &mut Ui, tx: &mut Tx| s.clear_search(tx));
    }
    row().key("bar").w_full().pl(pad(l)).pr(16.0).pt(14.0).pb(6.0).child(field.build(&l.k).key("query").border(l.t.edge, l.t.line))
}

fn row_key(id: i64) -> String {
    format!("dictee-{id}")
}

fn line(s: &Ui, l: &Look, e: &HistoryEntry, on: bool, needle: &str) -> El {
    let t = &l.t;
    let id = e.id;
    let when = dates::from_utc(&e.created_at).map_or(String::new(), |d| dates::time(&d));
    let words = snippet(&e.text, needle);
    let (copy, copy_key) = (e.text.clone(), e.text.clone());
    let marks = found(&words, needle);
    // Dans Net, une rangée choisie est une pastille ; ailleurs, elle va d'un
    // bord à l'autre. Le texte, lui, ne bouge pas.
    let (out, inn) = if t.gutter > 0.0 { (pad(l) - 12.0, 12.0) } else { (0.0, pad(l)) };
    let r = row()
        .key(row_key(id))
        .role("option")
        .label(format!("{when}, {words}"))
        .focusable(true)
        .focus_selected(on)
        .w_full()
        .pl(inn)
        .pr(if out > 0.0 { 0.0 } else { 8.0 })
        .radius(if out > 0.0 { t.radius } else { 0.0 })
        .py(5.0)
        .gap(12.0)
        .fill(match (on, t.ruled()) {
            (false, _) => t.ink.alpha(0.0),
            // Dans le cahier, surlignée ; un trait se confondrait avec la marge.
            (true, true) => if t.dark { t.ink.alpha(0.13) } else { t.hover },
            (true, false) => t.picked(),
        })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, -2.0, t.accent)
        .on_press(move |s: &mut Ui, tx: &mut Tx| {
            s.look_at(id);
            tx.focus_when_shown("back", tx.by_keys());
        })
        .on_key(move |s: &mut Ui, ev: &KeyEvent, tx: &mut Tx| {
            let c = ev.key == Key::Command('c');
            if c {
                s.copy(&copy_key, tx);
            }
            c
        })
        .children((on && t.barred()).then(|| el().key("mark").absolute(0.0, 0.0).w(3.0).h_full().fill(t.accent)))
        .child(text(when).key("time").font(theme::number().lh(theme::body().line_px())).color(if on { t.ink } else { t.muted }).py(4.0).w(if s.s.look == "contraste" { 46.0 } else { 40.0 }))
        .child(
            text(words)
                .key("text")
                .font(theme::body())
                .color(t.ink)
                .wrap_anywhere()
                .max_lines(2)
                .py(4.0)
                .grow(1.0)
                .min_w(0.0)
                .text_highlights(marks.into_iter().map(|r| highlight(l, r))),
        )
        // Hors du parcours au clavier : Cmd+C sur la rangée fait pareil, et 300
        // arrêts de tabulation n'aident personne.
        .child(icon_button(l, "copy", &icons::COPY, "Copier", move |s, tx| s.copy(&copy, tx)).focusable(false));
    if out > 0.0 { col().key(format!("rang-{id}")).w_full().pl(out).pr(8.0).child(r) } else { r }
}

/// Combien il y en a, et tout effacer : rare et définitif, donc loin de la
/// recherche.
fn foot(s: &Ui, l: &Look, searching: bool) -> El {
    let t = &l.t;
    let n = s.history.len();
    let count = match (n, searching) {
        (SHOWN.., true) => format!("{SHOWN} premiers résultats"),
        (SHOWN.., false) => format!("Les {SHOWN} plus récentes"),
        (1, true) => "1 résultat".into(),
        (_, true) => format!("{n} résultats"),
        (1, false) => "1 dictée".into(),
        (_, false) => format!("{n} dictées"),
    };
    row()
        .key("foot")
        .w_full()
        .h(44.0)
        .pl(pad(l))
        .pr(8.0)
        .center_y()
        .border_sides([t.edge, 0.0, 0.0, 0.0], t.line)
        .child(text(count).key("count").live_region(rune::LiveRegion::Polite).font(theme::small()).color(t.muted).grow(1.0).min_w(0.0).truncate())
        .children((!searching).then(|| button(&l.k, "clear", "Tout effacer", ButtonVariant::GhostMuted, |s, _| s.confirm = Some(Confirm::ClearHistory))))
}

// ---- Le détail ----

fn detail(s: &Ui, l: &Look, e: &HistoryEntry, needle: &str) -> El {
    let t = &l.t;
    let id = e.id;
    let roomy = wide(l);
    let when = dates::from_utc(&e.created_at).map_or("Sans date".into(), |d| format!("{}, {}", dates::day(&d, &s.today), dates::time(&d)));
    let back = (!roomy).then(|| {
        row().key("top").w_full().px(pad(l) - 10.0).pt(8.0).child(
            row()
                .key("back")
                .role("button")
                .label("Retour à la liste")
                .focusable(true)
                .h(32.0)
                .pl(6.0)
                .pr(10.0)
                .gap(4.0)
                .center_y()
                .radius(t.round)
                .cursor(Cursor::Pointer)
                .hover(t.hover)
                .focus_ring(2.0, 0.0, t.accent)
                .on_press(move |s: &mut Ui, tx: &mut Tx| s.back_to_list(id, tx))
                .child(glyph(&BACK, 18.0, t.muted))
                .child(text("Retour à la liste").key("name").font(theme::label()).color(t.ink)),
        )
    });
    let page = col()
        .key("detail")
        .role("region")
        .label("Dictée ouverte")
        .h_full()
        .children(back)
        .child(
            col()
                .key("about")
                .w_full()
                .px(pad(l))
                .pt(if roomy { 20.0 } else { 8.0 })
                .pb(16.0)
                .gap(2.0)
                .child(text(when).key("when").role("heading").level(2).font(theme::heading()).color(t.ink))
                .child(text(facts(s, e)).key("facts").font(theme::small()).color(t.muted).wrap())
                .child(row().key("do").w_full().pt(12.0).child(actions(s, l, e, roomy))),
        )
        .child(el().key("rule").w_full().h(t.edge).fill(t.line))
        .child(
            // Une clé par dictée : la suivante s'ouvre en haut.
            col().key(format!("words-{id}")).grow(1.0).min_h(0.0).w_full().scroll(ScrollSpec::default()).scroll_edge_fade(16.0).child(
                text(e.text.clone())
                    .key("full")
                    .font(theme::body())
                    .color(t.ink)
                    .wrap_anywhere()
                    .selectable(true)
                    .w_full()
                    .max_w(680.0 + pad(l) * 2.0)
                    .px(pad(l))
                    .pt(18.0)
                    .pb(32.0)
                    .text_highlights(found(&e.text, needle).into_iter().map(|r| highlight(l, r))),
            ),
        );
    if roomy { page } else { page.on_escape(move |s: &mut Ui, tx: &mut Tx| s.back_to_list(id, tx)) }
}

fn actions(s: &Ui, l: &Look, e: &HistoryEntry, roomy: bool) -> El {
    let id = e.id;
    let bar = row().key("actions").w_full().gap(8.0).center_y();
    if s.deleting == Some(id) {
        // « Annuler » prend la place de « Supprimer » : un double clic n'efface rien.
        return bar
            .child(text("Supprimer définitivement ?").key("sure").live_region(rune::LiveRegion::Polite).font(theme::label()).color(l.t.ink).grow(1.0).min_w(0.0).wrap())
            .child(act(l, "yes", "Supprimer", ButtonVariant::Danger, move |s, tx| s.delete_entry(id, roomy, tx)))
            .child(act(l, "keep", "Annuler", ButtonVariant::Ghost, |s, tx| {
                s.deleting = None;
                tx.focus("delete", tx.by_keys());
            }))
            .on_escape(|s: &mut Ui, _: &mut Tx| s.deleting = None);
    }
    let (copy, again) = (e.text.clone(), e.text.clone());
    bar.child(copy_button(l, copy))
        .child(act(l, "again", "Réinsérer", ButtonVariant::Neutral, move |s, _| s.reinsert(again.clone())).help("Écrit ce texte dans la dernière app utilisée"))
        .child(el().key("push").grow(1.0))
        .child(act(l, "delete", "Supprimer", ButtonVariant::GhostMuted, move |s, tx| {
            s.deleting = Some(id);
            tx.focus("keep", tx.by_keys());
        }))
}

/// Les boutons de la dictée : ceux du kit, en plus grand.
fn act(l: &Look, key: &'static str, label: &str, variant: ButtonVariant, f: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    Button::new(label).variant(variant).control_size(ControlSize::Large).on_press(f).build(&l.k).key(key)
}

/// Copier, le geste de la page : à l'encre choisie, comme `kit::ink_button`.
fn copy_button(l: &Look, words: String) -> El {
    let t = &l.t;
    let (fill, ink, hover) = (t.primary, t.on_primary, if t.gutter > 0.0 { t.on_primary.alpha(0.14) } else { t.ink.alpha(0.18) });
    Button::new("Copier")
        .control_size(ControlSize::Large)
        .skin_with(move |k| k.fill(fill).ink(ink).hover(hover).sheen(None).shadows(Vec::new()))
        .on_press(move |s: &mut Ui, tx: &mut Tx| s.copy(&words, tx))
        .build(&l.k)
        .key("copy")
}

/// « 48,2 s de voix, 63 mots, Whisper Turbo allégé », sans ce qui manque.
fn facts(s: &Ui, e: &HistoryEntry) -> String {
    let mut all = Vec::new();
    let tenths = (e.duration_ms + 50) / 100;
    match tenths {
        0 => {}
        1..600 => all.push(format!("{},{} s de voix", tenths / 10, tenths % 10)),
        _ => all.push(format!("{} min {:02} s de voix", tenths / 600, tenths % 600 / 10)),
    }
    let n = e.text.split_whitespace().count();
    all.push(if n > 1 { format!("{n} mots") } else { format!("{n} mot") });
    if !e.model.is_empty() {
        all.push(s.model_name(&e.model));
    }
    all.join(", ")
}

// ---- Les mots cherchés ----

fn highlight(l: &Look, r: Range<usize>) -> TextHighlight {
    TextHighlight::new(r, l.t.accent.alpha(if l.t.dark { 0.32 } else { 0.18 }))
}

/// Où `needle` (déjà normalisé) se trouve dans `words`, en octets, avec la
/// même tolérance que la recherche : accents, casse et ponctuation ignorés.
fn found(words: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut plain = String::with_capacity(words.len());
    // Pour chaque octet de `plain` (tout y est ASCII ou espace), sa lettre.
    let mut from: Vec<Range<usize>> = Vec::with_capacity(words.len());
    for (at, c) in words.char_indices() {
        let here = at..at + c.len_utf8();
        if c.is_ascii_alphanumeric() || c == ' ' {
            plain.push(c.to_ascii_lowercase());
        } else if !c.is_ascii() || c.is_whitespace() {
            plain.push_str(&normalize(c.encode_utf8(&mut [0; 4])));
        }
        from.resize(plain.len(), here);
    }
    plain.match_indices(needle).map(|(i, m)| from[i].start..from[i + m.len() - 1].end).collect()
}

/// De quoi reconnaître une dictée sur deux lignes. Si le mot cherché est loin
/// dans le texte, l'extrait commence juste avant.
fn snippet(words: &str, needle: &str) -> String {
    const LONG: usize = 180;
    let flat = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let hit = found(&flat, needle).first().map_or(0, |r| r.start);
    let mut start = 0;
    if flat[..hit].chars().count() > 40 {
        let near = flat[..hit].char_indices().rev().nth(20).map_or(0, |(i, _)| i);
        start = flat[near..hit].find(' ').map_or(near, |i| near + i + 1);
    }
    let rest = &flat[start..];
    let end = rest.char_indices().nth(LONG).map_or(rest.len(), |(i, _)| i);
    format!("{}{}{}", if start > 0 { "… " } else { "" }, &rest[..end], if end < rest.len() { "…" } else { "" })
}

impl Ui {
    fn look_at(&mut self, id: i64) {
        self.expanded = Some(id);
        self.deleting = None;
    }

    fn back_to_list(&mut self, id: i64, tx: &mut Tx) {
        self.expanded = None;
        self.deleting = None;
        tx.scroll_into_view(row_key(id));
        tx.focus(row_key(id), tx.by_keys());
    }

    fn clear_search(&mut self, tx: &mut Tx) {
        self.query = TextEdit::new("");
        self.refresh_history();
        tx.focus("query", false);
    }

    /// Avec deux colonnes, la suivante s'ouvre ; sinon on revient à la liste.
    fn delete_entry(&mut self, id: i64, roomy: bool, tx: &mut Tx) {
        self.deleting = None;
        let Some(c) = self.ctl.clone() else { return };
        let at = self.history.iter().position(|e| e.id == id);
        let next = at.and_then(|i| self.history.get(i + 1).or(i.checked_sub(1).and_then(|p| self.history.get(p)))).map(|e| e.id);
        let r = c.history_delete(id);
        if self.try_or_say(r).is_none() {
            return;
        }
        self.expanded = next.filter(|_| roomy);
        self.refresh_history();
        self.say("Dictée supprimée");
        if let Some(n) = next {
            tx.scroll_into_view(row_key(n));
            tx.focus(row_key(n), tx.by_keys());
        }
    }

    /// Rend le focus à l'app précédente, puis y écrit le texte.
    pub(super) fn reinsert(&mut self, words: String) {
        let (Some(c), Some(h)) = (self.ctl.clone(), self.host.clone()) else { return };
        h.step_aside();
        let engine = Arc::clone(&c.engine);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            if let Err(e) = engine.inserter().insert(&words, std::time::Duration::ZERO) {
                log::warn!("réinsertion : {e}");
                c.report(e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::ui::{samples::SCENES, shell};
    use rune::{Env, Mods, Runtime};

    thread_local! {
        static CLOCK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    fn open(scene: &str, size: (f32, f32)) -> Runtime<Ui> {
        let mut s = Ui::new(Settings::default());
        SCENES.iter().find(|(n, _)| *n == scene).expect("scène connue").1(&mut s);
        let mut rt = Runtime::new(s, shell::view, size, Env::new(true, 1.0));
        settle(&mut rt);
        rt
    }
    fn settle(rt: &mut Runtime<Ui>) {
        // Le temps ne recule jamais d'un appel à l'autre.
        let from = CLOCK.get();
        CLOCK.set(from + 30);
        for i in from..from + 30 {
            rt.frame(f64::from(i) * 0.05);
        }
    }
    fn press(rt: &mut Runtime<Ui>, key: Key) {
        rt.key(KeyEvent { key, mods: Mods::default() });
        settle(rt);
    }
    fn focused(rt: &Runtime<Ui>) -> Option<String> {
        rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
    }
    fn shows(rt: &Runtime<Ui>, key: &str) -> bool {
        rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
    }

    #[test]
    fn arrows_read_along_when_there_is_room() {
        let mut rt = open("history", (1040.0, 720.0));
        assert!(shows(&rt, "words-1"), "la plus récente est déjà ouverte");
        rt.click("dictee-2");
        settle(&mut rt);
        assert_eq!(focused(&rt).as_deref(), Some("dictee-2"));
        press(&mut rt, Key::Down);
        assert_eq!(rt.state.expanded, Some(3));
        assert!(shows(&rt, "words-3"));
        press(&mut rt, Key::End);
        assert_eq!(rt.state.expanded, Some(6), "les flèches passent d'un jour à l'autre");
    }

    #[test]
    fn narrow_window_goes_to_the_text_and_back_to_the_same_row() {
        let mut rt = open("history-full", (680.0, 520.0));
        assert!(!shows(&rt, "detail"));
        rt.click("dictee-1000");
        settle(&mut rt);
        assert!(shows(&rt, "detail") && !shows(&rt, "list"));
        press(&mut rt, Key::Escape);
        assert!(shows(&rt, "list") && rt.state.expanded.is_none());
        for _ in 0..40 {
            press(&mut rt, Key::Down);
        }
        assert_eq!(rt.state.expanded, None, "les flèches n'ouvrent pas");
        assert_eq!(focused(&rt).as_deref(), Some("dictee-960"));
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.expanded, Some(960));
        assert_eq!(focused(&rt).as_deref(), Some("back"));
        press(&mut rt, Key::Text(" ".into()));
        assert_eq!(focused(&rt).as_deref(), Some("dictee-960"));
        let y = rt.elements().iter().find(|e| e.key.as_deref() == Some("dictee-960")).map(|e| e.rect[1]).unwrap();
        assert!((80.0..470.0).contains(&y), "la rangée quittée est à l'écran ({y})");
    }

    #[test]
    fn search_goes_to_the_first_result_and_clears() {
        let mut rt = open("history-search", (680.0, 520.0));
        let first = row_key(rt.state.history[0].id);
        rt.click("query");
        settle(&mut rt);
        press(&mut rt, Key::Down);
        assert_eq!(focused(&rt), Some(first), "la flèche descend dans la liste sans ouvrir");
        assert_eq!(rt.state.expanded, None);
        rt.click("query");
        settle(&mut rt);
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.query.text, "");
    }

    #[test]
    fn double_click_on_delete_deletes_nothing() {
        let mut rt = open("history-open", (1040.0, 720.0));
        let [x, y, w, h] = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("delete")).unwrap().rect;
        rt.click("delete");
        settle(&mut rt);
        assert_eq!(rt.state.deleting, Some(3));
        let keep = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("keep")).unwrap().rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        assert!(keep[0] <= cx && cx <= keep[0] + keep[2] && keep[1] <= cy && cy <= keep[1] + keep[3], "Annuler est sous la souris");
        rt.click("dictee-2");
        settle(&mut rt);
        assert_eq!(rt.state.deleting, None, "la question suit sa dictée");
    }

    #[test]
    fn found_ignores_accents_case_and_punctuation() {
        let words = "Ça marche : l'Œuvre du n° 4, vérifiée.";
        let hit = |q: &str| found(words, &normalize(q)).into_iter().map(|r| &words[r]).collect::<Vec<_>>();
        assert_eq!(hit("ca MARCHE"), ["Ça marche"]);
        assert_eq!(hit("verifiee"), ["vérifiée"]);
        assert_eq!(hit("introuvable"), Vec::<&str>::new());
        assert!(found(words, "").is_empty());
    }

    #[test]
    fn snippet_shows_the_word_that_was_searched() {
        let long = format!("{}le numéro de Kossi est là. {}", "bla bla\n".repeat(200), "suite ".repeat(200));
        let s = snippet(&long, "numero de kossi");
        assert!(s.starts_with("… ") && s.ends_with('…') && s.contains("numéro de Kossi"), "{s}");
        assert!(s.chars().count() < 190);
        assert_eq!(snippet("ok", ""), "ok");
        assert!(!snippet(&"é".repeat(5000), "e").is_empty());
    }
}
