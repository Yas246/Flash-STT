//! Sessions : longues transcriptions (réunion, vidéo, cours).
//!
//! Au repos : la liste des sessions passées, et à côté la session ouverte ou,
//! à défaut, ce qui sera écouté. Pendant une session, le texte prend toute la
//! page. Démarrer et Arrêter sont au même endroit.

use rune::{Cursor, El, LiveRegion, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, Progress};

use super::kit::{
    Look, blank, button, choice, frame, glyph, group, icon_button, ink_button, keycaps, megabytes, note, pad, page_with, panel, section, setting, split, switch, wide,
};
use super::overlay::clock;
use super::stage::{Line, write};
use super::{Page, Tab, Ui, dates, icons, theme};
use crate::platform::PC_SOUND;
use crate::session::SessionEntry;
use crate::state::SystemState;

pub fn view(s: &Ui, l: &Look) -> El {
    if s.session.running { live(s, l) } else { idle(s, l) }
}

// ---- Au repos ----

fn idle(s: &Ui, l: &Look) -> El {
    let start = ink_button(l, "toggle", "Démarrer", |s, _| {
        if let Some(c) = &s.ctl {
            c.session_toggle();
        }
    });
    let reading = reader(s, l);
    let sub = if !wide(l) && reading.is_some() {
        ""
    } else if PC_SOUND {
        "Pour une réunion, une vidéo ou un cours : tout est transcrit ici, rien n'est tapé ailleurs."
    } else {
        "Pour une réunion ou un cours : tout est transcrit ici, rien n'est tapé ailleurs."
    };
    if reading.is_none() && (!wide(l) || s.sessions.is_empty()) {
        let mut body: Vec<El> = notice(s, l).into_iter().collect();
        body.extend(options(s, l));
        body.push(archive(s, l));
        return page_with(l, "sessions", "Sessions", sub, vec![start], body);
    }
    let ready = col()
        .key("ready")
        .scroll(ScrollSpec::default())
        .child(col().key("options").w_full().max_w(620.0 + pad(l) * 2.0).px(pad(l)).pt(15.0).pb(32.0).gap(28.0).children(options(s, l)));
    let body = col()
        .key("body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .children(notice(s, l).map(|n| row().key("notice-area").w_full().px(pad(l)).pt(16.0).child(n)))
        .child(split(l, list(s, l), reading, ready));
    frame(l, "sessions", "Sessions", sub, vec![start], body)
}

/// Ce qui n'a pas marché, ou une session sans un mot. Se ferme.
fn notice(s: &Ui, l: &Look) -> Option<El> {
    let t = &l.t;
    let v = &s.session;
    let (message, bad) = match &v.error {
        Some(e) => (e.as_str(), true),
        None if v.started.is_some() && !v.running && v.text.trim().is_empty() => ("Aucune parole entendue pendant cette session : il n'y a rien à garder.", false),
        None => return None,
    };
    Some(
        row()
            .key("notice")
            .w_full()
            .pl(14.0)
            .pr(6.0)
            .py(6.0)
            .gap(12.0)
            .center_y()
            .radius(t.round)
            .border(t.edge, if bad { t.danger } else { t.line })
            .live_region(LiveRegion::Polite)
            .child(text(message.to_string()).key("message").font(theme::small()).color(if bad { t.danger } else { t.ink }).wrap().grow(1.0).min_w(0.0))
            .child(icon_button(l, "dismiss", &icons::CLOSE, "Fermer ce message", |s, _| {
                s.session.error = None;
                if !s.session.running {
                    s.session.started = None;
                }
            })),
    )
}

/// Ce qui sera écouté à la prochaine session, et ce qui sera fait du texte.
fn options(s: &Ui, l: &Look) -> Vec<El> {
    let mut out = Vec::new();
    let both = s.s.session_source == "both";
    if PC_SOUND {
        let pick = |id: &'static str| move |s: &mut Ui, _: &mut Tx| { s.save(|x| x.session_source = id.into()); };
        out.push(
            group(l, "source", "Ce qui est écouté", vec![
                choice(l, "pc", !both, "Le son du PC", "Ce qui sort des haut-parleurs ou du casque. Ta voix n'est pas captée.", pick("pc")),
                choice(l, "both", both, "Le son du PC et ton micro", "Avec un casque, sinon le micro réentend les haut-parleurs et tout s'écrit en double.", pick("both")),
            ])
            .role("radiogroup")
            .label("Ce qui est écouté"),
        );
    }
    let mut rows = Vec::new();
    if !PC_SOUND || both {
        let change = button(&l.k, "mic", "Changer", ButtonVariant::Neutral, |s, _| {
            s.tab = Tab::Audio;
            s.go(Page::Settings);
        })
        .label("Changer de micro");
        let limit = if PC_SOUND { "" } else { "Pour une vidéo, mets le son sur haut-parleurs\u{a0}: le son du Mac ne peut pas être capté directement." };
        rows.push(setting(l, &format!("Micro : {}", mic(s)), limit, change));
    }
    rows.push(speakers(s, l));
    rows.push(setting(l, "Raccourci", "Démarre et arrête depuis n'importe quelle app.", keycaps(&s.s.hotkey_session, l.t.ink, l.t.line, l.t.page)));
    out.push(group(l, "next", if PC_SOUND { "Prochaine session" } else { "Ce qui est écouté" }, rows));
    out
}

fn mic(s: &Ui) -> &str {
    if s.s.audio_device.is_empty() { "celui du système" } else { &s.s.audio_device }
}

fn speakers(s: &Ui, l: &Look) -> El {
    let id = crate::diarize::FILE;
    let label = "Dire qui parle";
    let desc = "À la fin, le texte est découpé par personne (jusqu'à 8), avec l'heure.";
    let control = if s.diarize_ready {
        switch(l, "diarize", label, s.s.session_diarize, |s| {
            s.save(|x| x.session_diarize = !x.session_diarize);
        })
    } else if let Some(d) = s.downloads.get(id).filter(|d| !d.paused) {
        let pct = (d.done * 100).checked_div(d.total).unwrap_or(0);
        text(format!("Téléchargement, {pct} %")).key("pct").font(theme::number()).color(l.t.ink)
    } else {
        let label = if s.downloads.contains_key(id) { "Reprendre".to_string() } else { format!("Télécharger ({})", megabytes(crate::diarize::SIZE_MB)) };
        button(&l.k, "get", &label, ButtonVariant::Neutral, |s, _| {
            s.download(crate::diarize::REPO.into(), crate::diarize::FILE.into());
        })
    };
    setting(l, label, desc, control)
}

// ---- Sessions passées ----

fn folder(l: &Look) -> El {
    button(&l.k, "folder", "Ouvrir le dossier", ButtonVariant::GhostMuted, |s, tx| {
        if let Some(c) = s.ctl.clone() {
            let dir = c.paths.sessions();
            let r = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| tx.open_path(&dir).map_err(|e| e.to_string()));
            s.try_or_say(r);
        }
    })
}

/// La liste à la suite des options, quand il n'y a qu'une colonne.
fn archive(s: &Ui, l: &Look) -> El {
    let body = if s.sessions.is_empty() {
        blank(l, &icons::SESSIONS, "Aucune session pour l'instant", "Chaque session terminée est gardée ici et dans un fichier texte, sur ta machine.", None)
    } else {
        rows(s, l, l.t.inset)
    };
    section(l, "past", "Sessions passées", "", (!s.sessions.is_empty()).then(|| folder(l)), panel(l).child(body))
}

/// La même, en colonne à gauche.
fn list(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    col()
        .key("list")
        .child(
            row()
                .key("list-head")
                .w_full()
                .h(52.0)
                .pl(pad(l))
                .pr(12.0)
                .center_y()
                .justify_between()
                .border_sides([0.0, 0.0, t.edge.min(1.0), 0.0], t.line)
                .child(text("Sessions passées").key("title").role("heading").level(2).font(theme::heading()).color(t.ink))
                .child(folder(l)),
        )
        .child(col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(rows(s, l, pad(l))))
}

fn rows(s: &Ui, l: &Look, inset: f32) -> El {
    let n = s.sessions.len();
    col()
        .key("rows")
        .role("listbox")
        .label("Sessions passées")
        .w_full()
        .focus_group()
        .children(s.sessions.iter().enumerate().map(|(i, e)| past(s, l, e, inset, i + 1 < n)))
}

fn past(s: &Ui, l: &Look, e: &SessionEntry, inset: f32, rule: bool) -> El {
    let t = &l.t;
    let on = s.session_open.as_ref().is_some_and(|o| o.0 == e.name);
    let (day, hour) = when(s, &e.name);
    let title = if hour.is_empty() { day } else { format!("{day}, {hour}") };
    let name = e.name.clone();
    let r = col()
        .key(e.name.clone())
        .role("option")
        .label(format!("{title}, {}", size(e.words, e.speakers)))
        .a11y_selected(on)
        .w_full()
        .px(inset)
        .py(14.0)
        .gap(3.0)
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, -2.0, t.accent)
        .border_sides([0.0, 0.0, if rule { t.edge.min(1.0) } else { 0.0 }, 0.0], t.line)
        .on_press(move |s: &mut Ui| {
            if let Some(c) = s.ctl.clone() {
                let r = c.read_session(&name);
                if let Some(text) = s.try_or_say(r) {
                    s.session_open = Some((name.clone(), text));
                }
            }
        });
    if on { r.fill(t.picked()) } else { r.hover(t.hover) }
        .children((on && t.gutter == 0.0).then(|| el().key("mark").absolute(0.0, 0.0).w(3.0).h_full().fill(t.accent)))
        .child(text(title).key("when").font(theme::strong()).color(t.ink).w_full().truncate())
        .child(text(glued(&e.preview)).key("preview").font(theme::small()).color(t.muted).wrap().max_lines(2))
        .child(text(size(e.words, e.speakers)).key("size").font(theme::number()).color(t.muted))
}

fn when(s: &Ui, name: &str) -> (String, String) {
    dates::from_session_name(name).map_or((name.into(), String::new()), |d| (dates::day(&d, &s.today), dates::time(&d)))
}

/// « 12 890 mots, 8 voix »
fn size(words: usize, voices: usize) -> String {
    let n = words.to_string();
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out += if words > 1 { " mots" } else { " mot" };
    if voices > 0 {
        out += &format!(", {voices} voix");
    }
    out
}

// ---- Lecture ----

/// La session ouverte, ou celle qui vient de finir sans avoir pu être
/// enregistrée.
fn reader(s: &Ui, l: &Look) -> Option<El> {
    let v = &s.session;
    if let Some((name, full)) = &s.session_open {
        let (day, hour) = when(s, name);
        let entry = s.sessions.iter().find(|e| e.name == *name);
        let mut about = entry.map_or_else(|| size(full.split_whitespace().count(), 0), |e| size(e.words, e.speakers));
        if !hour.is_empty() {
            about = format!("{hour}, {about}");
        }
        if v.saved.as_ref().and_then(|p| p.file_name()).is_some_and(|f| f.to_string_lossy() == *name) {
            about += ". Fichier enregistré.";
        }
        let (file, reveal) = (name.clone(), name.clone());
        let more = vec![
            icon_button(l, "open", &icons::FILE, "Ouvrir le fichier", move |s, tx| s.open_session(&file, false, tx)),
            icon_button(l, "reveal", &icons::FOLDER, "Voir dans le dossier", move |s, tx| s.open_session(&reveal, true, tx)),
            icon_button(l, "close", &icons::CLOSE, "Fermer la lecture", |s, _| s.session_open = None),
        ];
        return Some(sheet(l, name, &day, &about, full, more));
    }
    (v.saved.is_none() && !v.text.trim().is_empty()).then(|| {
        let close = icon_button(l, "close", &icons::CLOSE, "Fermer et oublier ce texte", |s, _| s.session.text.clear());
        sheet(l, "unsaved", "Dernière session", "Le fichier n'a pas pu être enregistré. Copie le texte avant de quitter.", &v.text, vec![close])
    })
}

fn sheet(l: &Look, key: &str, title: &str, about: &str, full: &str, more: Vec<El>) -> El {
    let t = &l.t;
    let copy = full.to_string();
    col()
        .key(format!("read-{key}"))
        .child(
            row()
                .key("read-head")
                .w_full()
                .px(pad(l))
                .pt(10.0)
                .pb(12.0)
                .gap(16.0)
                .center_y()
                .child(
                    col()
                        .key("about")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(title.to_string()).key("title").role("heading").level(2).font(theme::hand(20.0, 32.0)).color(t.ink).wrap())
                        .child(text(about.to_string()).key("size").font(theme::number()).color(t.muted).wrap()),
                )
                .child(row().key("do").gap(2.0).center_y().child(button(&l.k, "copy", "Copier", ButtonVariant::Neutral, move |s, tx| s.copy(&copy, tx)).mr(6.0)).children(more)),
        )
        .child(
            col()
                .key("scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(col().key("sheet").w_full().px(pad(l)).pt(8.0).pb(40.0).child(transcript(l, full))),
        )
}

/// Un peu plus grand que le reste de l'interface : on y passe du temps.
fn reading() -> TextStyle {
    let mut f = theme::body();
    f.size *= 1.1;
    let line = (f.size * 1.65).round();
    f.lh(line)
}

/// En français, « ? » ne commence jamais une ligne.
fn glued(p: &str) -> String {
    let mut out = p.to_string();
    for mark in ["?", "!", ":", ";", "»"] {
        out = out.replace(&format!(" {mark}"), &format!("\u{a0}{mark}"));
    }
    out.replace("« ", "«\u{a0}")
}

/// Le texte, en paragraphes d'une largeur confortable (70 à 80 signes), avec
/// qui parle et quand. Se sélectionne d'un bout à l'autre, à la souris ou au
/// clavier.
fn transcript(l: &Look, full: &str) -> El {
    let t = &l.t;
    let font = reading();
    let blocks = full.lines().filter(|p| !p.trim().is_empty()).enumerate().map(|(i, line)| {
        let (tag, said) = label(line);
        let head = &line[..line.len() - said.len()];
        col()
            .key(i.to_string())
            .w_full()
            .gap(font.size * 0.75)
            .children((!tag.who.is_empty() || !tag.at.is_empty()).then(|| {
                row()
                    .key("who")
                    .gap(8.0)
                    .mb(font.size * -0.55)
                    .children((!tag.who.is_empty()).then(|| text(tag.who.to_string()).key("name").font(theme::strong()).color(t.ink)))
                    .child(text(tag.at.to_string()).key("at").font(theme::number().lh(theme::strong().line_px())).color(t.muted))
            }))
            .children(paragraphs(said).into_iter().enumerate().map(|(k, p)| {
                let p = text(glued(p)).key(format!("p{k}")).font(font).color(t.ink).wrap().selectable(true).copy_breaks(2, 2);
                if k == 0 && !head.is_empty() { p.copy_prefix(head) } else { p }
            }))
    });
    col()
        .key("transcript")
        .w_full()
        .max_w(font.size * 38.0)
        .gap(font.size * 1.25)
        .selection_group(true)
        .caret_browsing(true)
        .label("Texte de la session")
        .children(blocks)
}

#[derive(Debug, PartialEq, Default)]
struct Tag<'a> {
    at: &'a str,
    who: &'a str,
}

/// « [03:12] Intervenant 2 : texte », tel qu'écrit par `diarize::label`.
fn label(line: &str) -> (Tag<'_>, &str) {
    let mut tag = Tag::default();
    let mut rest = line;
    if let Some((at, after)) = rest.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        if !at.is_empty() && at.chars().all(|c| c.is_ascii_digit() || c == ':') {
            (tag.at, rest) = (at, after);
        }
    }
    if let Some((who, after)) = rest.split_once(" : ") {
        if who.strip_prefix("Intervenant ").is_some_and(|n| n.parse::<u32>().is_ok()) {
            (tag.who, rest) = (who, after);
        }
    }
    (tag, rest)
}

/// Le moteur écrit toute une session d'un seul tenant : on va à la ligne à la
/// fin d'une phrase, dès que le paragraphe est assez long.
fn paragraphs(said: &str) -> Vec<&str> {
    const LONG: usize = 380;
    let mut out = Vec::new();
    let (mut from, mut end) = (0, false);
    for (i, c) in said.char_indices() {
        if end && c == ' ' && i - from >= LONG && said.len() - i > LONG / 3 {
            out.push(said[from..i].trim());
            from = i;
        }
        end = matches!(c, '.' | '?' | '!' | '…') || end && c == '»';
    }
    out.push(said[from..].trim());
    out
}

// ---- Pendant une session ----

fn live(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let v = &s.session;
    let listening = !v.stopping && !v.diarizing;
    let (title, sub) = if v.diarizing {
        ("Je sépare les voix…", "Le texte est déjà enregistré. Tu peux faire autre chose en attendant.")
    } else if v.stopping {
        ("Je termine…", "Les dernières secondes sont en train de s'écrire.")
    } else if s.wave.is_flat_line() {
        ("Session en cours", "Aucun son pour l'instant.")
    } else {
        ("Session en cours", "Le texte arrive toutes les 20 à 30 secondes.")
    };
    let mut actions = Vec::new();
    if listening {
        actions.push(voice(s, l));
        let time = clock(v.started.map_or(0, |t| t.elapsed().as_secs()));
        actions.push(text(time.clone()).key("time").label(format!("Durée {time}")).font(theme::hand(24.0, 44.0).features("'tnum' 1")).color(t.ink).mr(8.0));
        actions.push(ink_button(l, "toggle", "Arrêter", |s, _| {
            if let Some(c) = &s.ctl {
                c.session_toggle();
                s.session.stopping = true;
            }
        }));
    }
    let words = if v.text.trim().is_empty() {
        note(l, "waiting", if listening { "J'écoute. Les premiers mots s'écriront ici." } else { "Rien d'écrit pour l'instant." })
    } else {
        transcript(l, &v.text)
    };
    let body = col()
        .key("live")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .children((!listening).then(|| Progress::new(None).height(3.0).color(t.accent).build(&l.k)))
        .children(notice(s, l).map(|n| row().key("notice-area").w_full().px(pad(l)).pt(16.0).child(n)))
        .child(
            col()
                .key("scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::stick_bottom())
                .child(col().key("sheet").w_full().px(pad(l)).pt(24.0).pb(32.0).child(words)),
        )
        .child(foot(s, l));
    frame(l, "sessions", title, sub, actions, body)
}

/// Ta voix, à côté du temps : la preuve que ça écoute. Sa place est gardée
/// pendant les silences.
fn voice(s: &Ui, l: &Look) -> El {
    let w = (l.width * 0.14).clamp(76.0, 180.0);
    // `write` ne remplit qu'une partie de la largeur annoncée.
    let line = Line { state: SystemState::Recording, preview: "", wave: &s.wave, width: w * 1.55, unit: 7.0, lines: 1, t: l.t, meter_bar: s.s.meter_style == "bar" };
    let heard = line.meter_bar || s.wave.voiced() > 0;
    row().key("voice").a11y_hidden().w(w).h(44.0).center_y().children(heard.then(|| write(&line)))
}

/// Ce qui est écouté, et de quoi reprendre le texte sans attendre la fin.
fn foot(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let source = match (PC_SOUND, s.s.session_source == "both") {
        (false, _) => format!("Micro : {}", mic(s)),
        (true, false) => "Son du PC".into(),
        (true, true) => format!("Son du PC et micro : {}", mic(s)),
    };
    let split = s.diarize_ready && s.s.session_diarize && !s.session.diarizing;
    let source = if split { format!("{source}. Les voix seront séparées à la fin.") } else { source };
    let copy = s.session.text.clone();
    let words = copy.split_whitespace().count();
    row()
        .key("foot")
        .w_full()
        .min_h(48.0)
        .px(pad(l))
        .py(6.0)
        .gap(10.0)
        .center_y()
        .border_sides([t.edge, 0.0, 0.0, 0.0], t.line)
        .child(glyph(if PC_SOUND { &icons::SOUND } else { &icons::MIC }, 17.0, t.muted))
        .child(text(source).key("source").font(theme::small()).color(t.muted).grow(1.0).min_w(0.0).truncate())
        .children((words > 0).then(|| text(size(words, 0)).key("count").font(theme::number()).color(t.muted)))
        .children((words > 0).then(|| button(&l.k, "copy", "Copier", ButtonVariant::Ghost, move |s, tx| s.copy(&copy, tx))))
}

impl Ui {
    fn open_session(&mut self, name: &str, reveal: bool, tx: &mut Tx) {
        let Some(c) = self.ctl.clone() else { return };
        let r = c.session_path(name).and_then(|p| if reveal { tx.reveal_path(&p) } else { tx.open_path(&p) }.map_err(|e| e.to_string()));
        self.try_or_say(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_gives_who_and_when() {
        let (tag, said) = label("[1:03:12] Intervenant 2 : Oui : à 14 h.");
        assert_eq!((tag, said), (Tag { at: "1:03:12", who: "Intervenant 2" }, "Oui : à 14 h."));
        assert_eq!(label("[00:05] Musique.").1, "Musique.");
        assert_eq!(label("[note] Rappel : rien").1, "[note] Rappel : rien");
    }

    #[test]
    fn a_long_session_is_cut_between_sentences_and_loses_nothing() {
        let said = "Voilà une phrase déjà bien assez longue pour compter. ".repeat(40);
        let parts = paragraphs(said.trim());
        assert!(parts.len() > 3 && parts.iter().all(|p| p.ends_with('.') && p.len() < 520));
        assert_eq!(parts.join(" "), said.trim());
        assert_eq!(paragraphs("ok"), ["ok"]);
    }

    #[test]
    fn selecting_everything_copies_who_and_when() {
        use rune::{Env, Key, KeyEvent, Mods, Runtime};
        let mut s = Ui::new(crate::settings::Settings::default());
        (super::super::samples::SCENES.iter().find(|x| x.0 == "session-past").unwrap().1)(&mut s);
        let mut rt = Runtime::new(s, super::super::shell::view, (1040.0, 720.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        rt.update(|_, tx| tx.select_all_text("transcript"));
        rt.frame(0.1);
        rt.key(KeyEvent { key: Key::Command('c'), mods: Mods { cmd: true, ..Mods::default() } });
        rt.frame(0.2);
        let copied = board.text().map(|t| t.to_string()).unwrap_or_default();
        assert!(copied.starts_with("[00:00] Intervenant 1 : Bon, on commence."), "{copied}");
        assert!(copied.contains("\n\n[00:14] Intervenant 2 : Oui.\n\n[00:16] Intervenant 3 : Moi"), "{copied}");
    }
}
