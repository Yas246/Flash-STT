//! Dictée : est-ce prêt, comment commencer, qu'est-ce que je viens de dicter.
//! La feuille répond aux trois ; les dictées d'avant et les fichiers suivent.

use rune::{Cursor, El, FileDialogOptions, LiveRegion, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Progress};
use std::path::PathBuf;

use super::kit::{self, Choice, Look, badge, button, frame, framed, glyph, group, icon_button, ink_button, keycaps, pad, panel, section, select};
use super::stage::{Line, ruling, write_on};
use super::theme;
use super::{FileJob, Page, Ui, dates, icons};
use crate::history::HistoryEntry;
use crate::models::SUGGESTED;
use crate::settings::{InsertionMode, RecordMode};
use crate::state::SystemState;

const AUDIO: [&str; 9] = ["wav", "mp3", "m4a", "ogg", "flac", "aac", "mp4", "mkv", "webm"];
/// Lignes offertes à la voix. Au repos, la dernière porte la légende.
const LINES: usize = 4;
/// Dernier choix du menu des modèles : il ouvre la page Modèles.
const MORE: &str = "+";

pub fn view(s: &Ui, l: &Look, layer: &mut Vec<El>) -> El {
    if !s.model_ready() {
        return frame(l, "home", "Dictée", "", Vec::new(), scroll(first_model(s, l)));
    }
    let last = last(s);
    // Ce qui est déjà sur la feuille n'est pas répété dessous.
    let before: Vec<&HistoryEntry> = s.history.iter().skip(usize::from(last.is_some())).take(if l.width > 1100.0 { 8 } else { 5 }).collect();
    let below = col()
        .key("below")
        .w_full()
        .max_w(kit::MEASURE + pad(l) * 2.0)
        .px(pad(l))
        .gap(28.0)
        .children(file(s, l))
        .children((!before.is_empty()).then(|| recent(s, l, &before)));
    let body = col()
        .key("page")
        .w_full()
        .pt(if l.t.ruled() { 8.0 } else { 24.0 })
        .pb(32.0)
        .gap(28.0)
        .children(access(s, l))
        .child(stage(s, l, last))
        .child(below);
    let actions = vec![
        button(&l.k, "file", "Transcrire un fichier", ButtonVariant::Neutral, pick).help("Audio ou vidéo. Tu peux aussi le lâcher sur cette page."),
        picker(s, l, layer),
    ];
    col()
        .key("drop")
        // Un fichier se lâche n'importe où sur la page.
        .accepts_extensions(&AUDIO)
        .on_drop_hover(|s: &mut Ui, on: bool, _: &mut Tx| s.dropping = on)
        .on_drop_files(|s: &mut Ui, files: &[PathBuf], _: &mut Tx| {
            s.dropping = false;
            if let Some(f) = files.first() {
                s.transcribe(f.clone());
            }
        })
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(framed(l, "home", "Dictée", "", actions, scroll(body), super::kit::MEASURE))
        .children(s.dropping.then(|| landing(l)))
}

fn scroll(body: El) -> El {
    col().key("scroll").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(body)
}

/// Largeur de ce qui s'écrit dans la page.
fn inner(l: &Look) -> f32 {
    (l.width - pad(l) * 2.0).min(kit::MEASURE)
}

fn picker(s: &Ui, l: &Look, layer: &mut Vec<El>) -> El {
    let mut options: Vec<(String, String)> =
        s.catalog.iter().filter(|m| m.installed).map(|m| (m.info.id.clone(), m.info.name.clone())).collect();
    if !options.iter().any(|o| o.0 == s.s.model_name) {
        options.push((s.s.model_name.clone(), s.model_name(&s.s.model_name)));
    }
    options.push((MORE.into(), "Autres modèles…".into()));
    let choice = Choice { key: "model", label: "Modèle de transcription", current: &s.s.model_name, options, width: 196.0 };
    select(&l.k, s, choice, layer, |s, id, _| {
        if id == MORE {
            s.go(Page::Models);
        } else if let Some(c) = s.ctl.clone() {
            let r = c.set_model(id);
            s.try_or_say(r);
        }
    })
}

// ---- La feuille ----

/// La dernière dictée reste sur la feuille jusqu'à la prochaine.
fn last(s: &Ui) -> Option<&HistoryEntry> {
    (!matches!(s.state, SystemState::Recording | SystemState::Transcribing)).then(|| s.history.first()).flatten()
}

/// Un interligne de la feuille.
fn unit(l: &Look) -> f32 {
    if l.width < 700.0 { 11.0 } else { 13.0 }
}

/// L'état et le geste en haut, ce qui est dicté dessous. Sa hauteur ne change
/// jamais : le bouton reste sous le pointeur d'un clic à l'autre.
fn stage(s: &Ui, l: &Look, last: Option<&HistoryEntry>) -> El {
    let t = &l.t;
    if t.ruled() {
        return col()
            .key("stage")
            .w_full()
            .child(row().key("top").w_full().max_w(kit::MEASURE + pad(l) * 2.0).px(pad(l)).pb(14.0).child(bar(s, l)))
            .child(sheet(s, l, last));
    }
    let live = matches!(s.state, SystemState::Recording | SystemState::Transcribing);
    row().key("stage").w_full().max_w(kit::MEASURE + pad(l) * 2.0).px(pad(l)).child(
        panel(l)
            .border(t.edge, if live { t.accent } else { t.line })
            .key("card")
            .child(row().key("top").w_full().px(t.inset).py(14.0).border_sides([0.0, 0.0, t.edge.min(1.0), 0.0], t.line).child(bar(s, l)))
            .child(sheet(s, l, last)),
    )
}

/// Où on en est, comment commencer ou finir, et le bouton qui le fait.
fn bar(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let caps = |k: &str| keycaps(k, t.ink, t.line, t.page);
    let say = |m: &'static str| text(m).font(theme::body()).color(t.muted);
    // Le raccourci tient sur une ligne, même en fenêtre étroite.
    let tight = l.width < 700.0;
    let (write, discard) = if tight { ("écrire", "jeter") } else { ("pour écrire,", "pour jeter") };
    let (hold, press) = if tight { ("Partout, maintiens", "Partout, appuie sur") } else { ("Dans n'importe quelle app, maintiens", "Dans n'importe quelle app, appuie sur") };
    let mac = cfg!(target_os = "macos");
    let (name, hint) = match s.state {
        SystemState::Recording if s.talking => ("Je t'écoute, dis ce que tu veux", vec![caps("escape"), say("pour finir")]),
        SystemState::Idle if mac => ("Prêt", vec![say(press), caps(&s.s.hotkey), say("et dis ce que tu veux")]),
        SystemState::Recording => (
            "Micro ouvert",
            match s.s.record_mode {
                RecordMode::PushToTalk => vec![say("Relâche pour écrire,"), caps("escape"), say(discard)],
                RecordMode::Vad => vec![say("S'arrête quand tu te tais,"), caps("escape"), say(discard)],
                RecordMode::Manual => vec![caps(if mac { &s.s.hotkey_dictate } else { &s.s.hotkey }), say(write), caps("escape"), say(discard)],
            },
        ),
        SystemState::Transcribing => ("Un instant", vec![say("Le texte arrive dans ton app.")]),
        SystemState::Paused => ("En pause, la mémoire est libérée", vec![caps(&s.s.hotkey_pause), say("pour reprendre")]),
        SystemState::Session => ("Session en cours", vec![say("Le texte s'affiche dans Sessions, rien n'est tapé ailleurs.")]),
        SystemState::Idle => (
            "Prêt",
            match s.s.record_mode {
                RecordMode::PushToTalk => vec![say(hold), caps(&s.s.hotkey), say("et parle")],
                _ => vec![say(press), caps(&s.s.hotkey), say("et parle")],
            },
        ),
    };
    let go = match s.state {
        SystemState::Recording if s.talking => Some("Finir"),
        SystemState::Recording => Some("Écrire"),
        SystemState::Idle if mac => Some("Parler"),
        SystemState::Idle => Some("Dicter"),
        SystemState::Paused => Some("Réactiver"),
        SystemState::Session => Some("Voir la session"),
        SystemState::Transcribing => None,
    };
    row()
        .key("bar")
        .w_full()
        .min_h(54.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .key("how")
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text(name).key("state").live_region(LiveRegion::Polite).font(theme::heading()).color(t.ink).wrap())
                .child(row().key("hint").w_full().gap(8.0).center_y().flex_wrap().children(hint.into_iter().enumerate().map(|(i, e)| e.key(i.to_string())))),
        )
        .children((s.state == SystemState::Recording && !s.talking).then(|| {
            Button::new("Jeter")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::ExtraLarge)
                .on_press(|s: &mut Ui, _: &mut Tx| {
                    if let Some(c) = s.ctl.clone() {
                        c.cancel_recording();
                    }
                })
                .build(&l.k)
                .key("discard")
        }))
        .children(go.map(|name| {
            ink_button(l, "go", name, |s, _| {
                let Some(c) = s.ctl.clone() else { return };
                #[cfg(target_os = "macos")]
                if s.talking {
                    c.talk_close();
                    return;
                }
                #[cfg(target_os = "macos")]
                if s.state == SystemState::Idle {
                    c.talk_open();
                    return;
                }
                match s.state {
                    SystemState::Paused => c.toggle_pause(),
                    SystemState::Session => s.go(Page::Sessions),
                    _ => c.toggle_recording(),
                }
            })
        }))
}

/// Là où la voix s'écrit. Dans le cahier, la réglure va d'un bord à l'autre et
/// tout est posé dessus.
fn sheet(s: &Ui, l: &Look, last: Option<&HistoryEntry>) -> El {
    let t = &l.t;
    let u = unit(l);
    let line = if t.ruled() { u * 4.0 } else { (u * 2.75).round() };
    let (x, y) = if t.ruled() { (pad(l), 0.0) } else { (t.inset, 14.0) };
    let width = inner(l) - if t.ruled() { 0.0 } else { (t.inset + t.edge) * 2.0 };
    let font = theme::hand(u / theme::X_HEIGHT, line);
    let foot = if t.ruled() { theme::baseline(&font) - u * 4.0 + 1.0 } else { 8.0 };
    let height = line * LINES as f32 + y * 2.0 + foot;
    let sheet = el().key("sheet").w_full().h(height).clip_y().child(ruling(l.t, u, theme::baseline(&font), true));
    // La dernière ligne : ce qui accompagne le texte.
    let caption = row().key("caption").absolute(x, y + line * (LINES - 1) as f32 + foot).w(width).h(line).gap(6.0).center_y();
    let place = |e: El| col().key("on").absolute(x, y).w(width).child(e);
    let Some(e) = last else {
        if s.history.is_empty() && !matches!(s.state, SystemState::Recording | SystemState::Transcribing) {
            let order = s.s.voice_commands.then(|| caption.child(text(if cfg!(target_os = "macos") { "Je peux aussi agir : dis « Ouvre Notes et écris bonjour »." } else { "Tu peux aussi ouvrir une app : dis « Ouvre Calculatrice »." }).key("order").font(theme::small()).color(t.muted).truncate()));
            return sheet.child(place(text("Tes mots s'écriront ici.").key("said").font(font).color(t.muted))).children(order);
        }
        let live = Line { state: s.state, preview: &s.preview, wave: &s.wave, width, unit: u, lines: LINES, t: l.t, meter_bar: s.s.meter_style == "bar" };
        return sheet.child(place(write_on(&live, line)));
    };
    let (copy, again) = (e.text.clone(), e.text.clone());
    let when = dates::from_utc(&e.created_at).map_or(String::new(), |d| format!("Dernière dictée : {} à {}", dates::day(&d, &s.today).to_lowercase(), dates::time(&d)));
    let said = text(e.text.clone()).key("said").w_full().font(font).color(t.ink).wrap().max_lines(LINES - 1).selectable(true);
    let caption = caption
        .child(text(when).key("when").font(theme::number()).color(t.muted).grow(1.0).min_w(0.0).truncate())
        .child(
            button(&l.k, "again", "Réinsérer", ButtonVariant::GhostMuted, move |s, _| s.reinsert(again.clone()))
                .help("Écrit ce texte dans la dernière app utilisée"),
        )
        .child(button(&l.k, "copy", "Copier", ButtonVariant::Neutral, move |s, tx| s.copy(&copy, tx)));
    sheet.child(place(said)).child(caption)
}

// ---- Sous la feuille ----

/// macOS demande un accord avant de laisser une app écrire dans les autres.
fn access(s: &Ui, l: &Look) -> Option<El> {
    (!s.can_type && s.s.insertion_mode != InsertionMode::ClipboardOnly).then(|| {
        let words = |key: &'static str, m: &'static str| text(m).key(key).color(l.t.ink).wrap();
        row().key("access").w_full().max_w(kit::MEASURE + pad(l) * 2.0).px(pad(l)).child(
            row()
                .key("notice")
                .w_full()
                .px(16.0)
                .py(12.0)
                .gap(20.0)
                .center_y()
                .radius(l.t.radius)
                .fill(l.t.blotter)
                .border(l.t.edge, l.t.margin)
                .child(
                    col()
                        .key("about")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(words("a", "Le texte est copié, pas encore écrit à ta place").font(theme::strong()))
                        .child(words("b", "Autorise Flash STT dans Accessibilité pour qu'il écrive dans tes apps.").font(theme::small())),
                )
                .child(button(&l.k, "allow", "Autoriser", ButtonVariant::Neutral, |s, _| s.allow_typing())),
        )
    })
}

fn recent(s: &Ui, l: &Look, before: &[&HistoryEntry]) -> El {
    let t = &l.t;
    let rows = before.iter().map(|e| {
        let when = dates::from_utc(&e.created_at).map_or(String::new(), |d| match dates::day(&d, &s.today) {
            day if day == "Aujourd'hui" => dates::time(&d),
            day if day == "Hier" => day,
            _ => format!("{:02}/{:02}", d.day, d.month),
        });
        let full = e.text.clone();
        row()
            .key(e.id.to_string())
            .role("button")
            .label(format!("Copier : {}", e.text))
            .w_full()
            .px(t.inset)
            .py(10.0)
            .gap(16.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .hover(t.hover)
            .focus_ring(2.0, -2.0, t.accent)
            .help("Copier")
            .on_press(move |s: &mut Ui, tx: &mut Tx| s.copy(&full, tx))
            .child(text(when).key("when").font(theme::number()).color(t.muted).w(48.0).max_lines(1))
            .child(text(e.text.clone()).key("text").font(theme::body()).color(t.ink).truncate().grow(1.0).min_w(0.0))
            .child(glyph(&icons::COPY, 16.0, t.muted))
    });
    let all = button(&l.k, "all", "Tout l'historique", ButtonVariant::GhostMuted, |s, _| s.go(Page::History)).mr(-12.0);
    section(l, "recent", "Dictées récentes", "", Some(all), group(l, "list", "", rows.collect()))
}

// ---- Fichier audio ----

fn pick(_: &mut Ui, tx: &mut Tx) {
    let mut o = FileDialogOptions::new().filter("Audio et vidéo", &AUDIO);
    o.title = "Transcrire un fichier".into();
    tx.open_file::<Ui>(o, |s, r, _| match r {
        Ok(Some(path)) => s.transcribe(path),
        Ok(None) => {}
        Err(e) => s.say_bad(e.to_string()),
    });
}

/// Le fichier demandé : il n'apparaît que s'il y en a un.
fn file(s: &Ui, l: &Look) -> Option<El> {
    let t = &l.t;
    let (name, body, done) = match &s.file {
        FileJob::Idle => return None,
        FileJob::Running(name) => (
            name,
            col()
                .gap(10.0)
                .child(text("Transcription en cours…").key("wait").live_region(LiveRegion::Polite).font(theme::small()).color(t.muted))
                .child(Progress::new(None).height(4.0).color(t.accent).build(&l.k)),
            false,
        ),
        FileJob::Done { name, text: out } => {
            let copy = out.clone();
            let body = col()
                .gap(12.0)
                .child(text(out.clone()).key("out").font(theme::body()).color(t.ink).wrap().max_lines(8).selectable(true))
                .child(row().key("do").child(button(&l.k, "copy", "Copier tout le texte", ButtonVariant::Neutral, move |s, tx| s.copy(&copy, tx))));
            (name, body, true)
        }
        FileJob::Failed { name, why } => {
            let body = col()
                .gap(12.0)
                .child(text(why.clone()).key("why").live_region(LiveRegion::Assertive).font(theme::body()).color(t.danger).wrap())
                .child(row().key("do").child(button(&l.k, "again", "Choisir un autre fichier", ButtonVariant::Neutral, pick)));
            (name, body, true)
        }
    };
    let head = row()
        .key("head")
        .w_full()
        .min_h(32.0)
        .gap(10.0)
        .center_y()
        .child(glyph(&icons::FILE, 18.0, t.muted))
        .child(text(name.clone()).key("name").role("heading").level(2).font(theme::strong()).color(t.ink).truncate().grow(1.0).min_w(0.0))
        .children(done.then(|| icon_button(l, "close", &icons::CLOSE, "Fermer ce fichier", |s, _| s.file = FileJob::Idle)));
    Some(panel(l).key("file").child(col().key("in").w_full().px(t.inset).pt(10.0).pb(16.0).gap(6.0).child(head).child(body.key("body").w_full())))
}

/// Un fichier survole la page : toute la page le reçoit.
fn landing(l: &Look) -> El {
    let t = &l.t;
    col().key("landing").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).px(16.0).py(16.0).fill(t.page).child(
        col()
            .key("target")
            .grow(1.0)
            .w_full()
            .center()
            .gap(10.0)
            .radius(t.radius)
            .border(2.0, t.accent)
            .child(glyph(&icons::FILE, 32.0, t.accent))
            .child(text("Lâche pour transcrire").key("t").font(theme::title()).color(t.ink)),
    )
}

// ---- Sans modèle ----

/// Aucun modèle n'est livré avec l'app : une seule chose à faire, en prendre un.
fn first_model(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let u = unit(l);
    let here: Vec<_> = s.catalog.iter().filter(|m| m.installed).collect();
    let coming: Vec<_> = s.catalog.iter().filter(|m| s.downloads.contains_key(&m.info.id)).collect();
    let away: Vec<_> = SUGGESTED.iter().filter_map(|id| s.catalog.iter().find(|m| m.info.id == *id && !m.installed && !s.downloads.contains_key(*id))).collect();
    let stopped = !coming.is_empty() && s.downloads.values().all(|d| d.paused);
    let (title, sub) = if stopped {
        ("Téléchargement en pause.", "Reprends quand tu veux, il continue là où il s'est arrêté.".to_string())
    } else if !coming.is_empty() {
        ("Ton modèle arrive.", "Dès qu'il est là, tu peux dicter. Cette page te le dira.".to_string())
    } else if here.is_empty() {
        ("Il te faut un modèle pour dicter.", format!("C'est lui qui écoute ta voix et l'écrit. Il se télécharge une seule fois et reste sur {}.", super::MACHINE))
    } else {
        ("Choisis le modèle à utiliser.", format!("Celui des réglages ({}) n'est pas sur {}.", s.model_name(&s.s.model_name), super::MACHINE))
    };
    let line = if t.ruled() { u * 4.0 } else { (u * 2.75).round() };
    let font = theme::hand(u / theme::X_HEIGHT, line);
    let words = text(title).key("said").font(font).color(t.ink);
    let words = if t.ruled() {
        let base = theme::baseline(&font);
        el().key("sheet").w_full().h(line + base + 1.0).child(ruling(l.t, u, base, true)).child(words.absolute(pad(l), line))
    } else {
        row().key("words").w_full().px(pad(l)).pt(24.0).child(words.wrap())
    };
    let rows = |list: &[&crate::controller::CatalogEntry]| list.iter().map(|m| super::models::model(s, l, m).key(m.info.id.clone())).collect::<Vec<_>>();
    let start = here.is_empty() && coming.is_empty();
    let mut parts = Vec::new();
    if !coming.is_empty() {
        parts.push(group(l, "coming", "", rows(&coming)));
    }
    if !here.is_empty() {
        parts.push(group(l, "here", &format!("Déjà sur {}", super::MACHINE), rows(&here)));
    }
    match away.split_first() {
        Some((best, others)) if start => {
            parts.push(advised(l, best));
            parts.push(group(l, "others", "Ou un autre", rows(others)));
        }
        // Pendant un téléchargement, plus rien à choisir.
        _ if !coming.is_empty() || away.is_empty() => {}
        _ => parts.push(group(l, "others", "À télécharger", rows(&away))),
    }
    let body = col()
        .key("first")
        .w_full()
        .max_w(kit::MEASURE + pad(l) * 2.0)
        .px(pad(l))
        .pt(if t.ruled() { 18.0 } else { 6.0 })
        .pb(32.0)
        .gap(24.0)
        .child(text(sub).key("sub").font(theme::body()).color(t.muted).wrap().max_w(620.0))
        .children(parts)
        .child(row().key("more").child(button(&l.k, "other", "Voir tous les modèles", ButtonVariant::GhostMuted, |s, _| s.go(Page::Models)).ml(-12.0)));
    col().key("page").w_full().child(words).child(body)
}

/// Le modèle conseillé, avec le seul bouton plein de la page.
fn advised(l: &Look, m: &crate::controller::CatalogEntry) -> El {
    let t = &l.t;
    let i = &m.info;
    let (id, repo) = (i.id.clone(), i.repo.clone());
    panel(l).key("advised").child(
        row()
            .key("in")
            .w_full()
            .px(t.inset)
            .py(18.0)
            .gap(20.0)
            .center_y()
            .child(
                col()
                    .key("about")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(
                        row()
                            .key("name")
                            .gap(10.0)
                            .center_y()
                            .child(text(i.name.clone()).key("n").font(theme::heading()).color(t.ink))
                            .child(badge(l, "best", "Conseillé", true)),
                    )
                    .child(text(i.description.clone()).key("desc").font(theme::small()).color(t.muted).wrap()),
            )
            .child(ink_button(l, "get", &format!("Télécharger ({})", kit::megabytes(i.size_mb)), move |s, _| s.download(repo.clone(), id.clone()))),
    )
}
