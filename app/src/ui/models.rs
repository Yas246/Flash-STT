//! Modèles : celui qui écrit, le tableau pour en choisir un autre, puis la
//! recherche sur Hugging Face, repliée.

use std::path::Path;

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, Kit, Progress, TextInput};

use super::kit::{Look, MEASURE, badge, button, bytes, empty, glyph, ink_button, megabytes, note, pad, page, panel, section};
use super::theme::{self, Style};
use super::{Download, MACHINE, Ui, icons};
use crate::controller::CatalogEntry;
use crate::models::{HfRepo, ModelInfo, SUGGESTED};

/// Un repère grossier : un rang sur cinq et le mot qui va avec. Tiré des
/// descriptions du catalogue, jamais d'une mesure ; sans rang quand on ne
/// sait pas.
type Level = (Option<u8>, &'static str);

/// Ce qui permet de comparer un modèle aux autres.
struct Facts {
    speed: Level,
    precision: Level,
    languages: &'static str,
    /// À qui ou à quelle machine il convient, en quelques mots.
    fit: &'static str,
}

fn facts(id: &str) -> Facts {
    let f = |speed, precision, languages, fit| Facts { speed, precision, languages, fit };
    let (slowest, slow, fast, faster) = ((Some(1), "La plus lente"), (Some(2), "Lente"), (Some(3), "Rapide"), (Some(4), "Très rapide"));
    let (basic, fair, good, great) = ((Some(1), "Basique"), (Some(2), "Correcte"), (Some(3), "Très bonne"), (Some(4), "Excellente"));
    let many = "Multilingue";
    match id {
        "ggml-large-v3-turbo-q5_0.bin" => f(fast, great, many, "Pour dicter tous les jours."),
        "nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf" => {
            f((Some(5), "La plus rapide"), (None, "Ponctuation moins sûre"), "40 langues", "Écrit pendant que tu parles.")
        }
        "ggml-small.bin" => f(fast, good, many, "Va bien sans carte graphique."),
        "ggml-tiny.bin" => f(faster, basic, many, "Pour essayer l'app en une minute."),
        "ggml-large-v3-turbo.bin" => f(fast, great, many, "Carte graphique conseillée."),
        "ggml-large-v3.bin" => f(slowest, (Some(5), "La meilleure"), many, "Lourd : carte graphique fortement conseillée."),
        "ggml-medium.bin" => f(slow, good, many, "Meilleur que Small, si rien ne presse."),
        "ggml-base.bin" => f(fast, fair, many, "Pour un ordinateur modeste."),
        "parakeet-unified-en-0.6b-Q8_0.gguf" => f(faster, (None, "Non classée"), "Anglais", "N'écrit pas le français. Va bien sans carte graphique."),
        _ => f((None, "Inconnue"), (None, "Inconnue"), "Inconnues", "Ajouté depuis Hugging Face."),
    }
}

/// Ce que ça donne en dictant : mesuré quand on l'a fait, sinon ce qu'en dit
/// le catalogue.
fn in_use(m: &ModelInfo) -> &str {
    match m.id.as_str() {
        "ggml-large-v3-turbo-q5_0.bin" => {
            "Il écrit quand tu as fini de parler : environ 0,6 s d'attente, ou aucune si tu marques une pause avant d'arrêter (mesuré sur un Mac M4 Pro)."
        }
        "nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf" => {
            "Il écrit pendant que tu parles. Le texte est prêt 0,1 à 0,3 s après ton dernier mot (mesuré sur un Mac M4 Pro). La ponctuation est un peu moins sûre qu'avec Whisper."
        }
        _ if m.description.is_empty() => "Il vient de Hugging Face : à toi de juger s'il écrit bien.",
        _ => &m.description,
    }
}

/// Les fichiers de modèle présents dans le dossier mais absents du catalogue :
/// ceux qu'on a pris sur Hugging Face.
pub fn found(dir: &Path, known: &[CatalogEntry]) -> Vec<CatalogEntry> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let id = f.file_name().into_string().ok()?;
            let model = [".bin", ".ggml", ".gguf"].iter().any(|e| id.to_lowercase().ends_with(e));
            if !model || !crate::models::writes_voice(&id) || known.iter().any(|k| k.info.id == id) {
                return None;
            }
            let size_mb = f.metadata().ok()?.len() / 1_000_000;
            let kind = if id.to_lowercase().ends_with(".gguf") { "gguf" } else { "whisper" };
            Some(CatalogEntry { info: ModelInfo { name: short(&id), id, repo: String::new(), description: String::new(), size_mb, kind }, installed: true })
        })
        .collect();
    all.sort_by(|a, b| a.info.id.cmp(&b.info.id));
    all
}

fn short(id: &str) -> String {
    id.trim_start_matches("ggml-").trim_end_matches(".bin").trim_end_matches(".ggml").trim_end_matches(".gguf").to_string()
}

pub fn view(s: &Ui, l: &Look) -> El {
    page(
        l,
        "models",
        "Modèles",
        &format!("Le modèle met ta voix en texte, sur {MACHINE} et sans internet."),
        now(s, l).into_iter().chain([compare(s, l), hugging_face(s, l)]).collect(),
    )
}

// ---- Celui qui écrit ----

/// En haut, le modèle qu'il faut prendre tant qu'aucun n'est prêt. Une fois
/// actif, il n'est plus que dans le tableau : l'afficher deux fois faisait
/// croire à un doublon.
fn now(s: &Ui, l: &Look) -> Option<El> {
    if s.model_ready() {
        return None;
    }
    let entry = |id: &str| s.catalog.iter().find(|m| m.info.id == id);
    if let Some((id, d)) = arriving(s) {
        let about = "Il deviendra ton modèle dès la fin du téléchargement.";
        return Some(section(l, "now", "Ton modèle arrive", "", None, lead(l, &s.model_name(id), None, about, None, Some(progress(l, d, id)))));
    }
    let suggested = SUGGESTED.iter().filter_map(|id| entry(id));
    if let Some(m) = suggested.clone().chain(&s.catalog).find(|m| m.installed) {
        let missing = format!("« {} » n'est plus sur {MACHINE} : tu ne peux pas dicter. Celui-ci est déjà là.", s.model_name(&s.s.model_name));
        let id = m.info.id.clone();
        let go = ink_button(l, "go", "Utiliser", move |s, _| choose(s, &id));
        return Some(section(l, "now", "Aucun modèle actif", &missing, None, lead(l, &m.info.name, Some(m.info.size_mb), &m.info.description, Some(go), None)));
    }
    let m = suggested.clone().next()?;
    let (repo, id) = (m.info.repo.clone(), m.info.id.clone());
    let go = ink_button(l, "go", "Télécharger", move |s, _| s.download(repo.clone(), id.clone()));
    let why = "Il faut un modèle pour dicter. Il se télécharge une seule fois.";
    Some(section(l, "now", "Commence par celui-ci", why, None, lead(l, &m.info.name, Some(m.info.size_mb), &m.info.description, Some(go), None)))
}

/// Sans modèle prêt, le premier téléchargé devient l'actif : c'est lui qu'on
/// montre en haut.
fn arriving(s: &Ui) -> Option<(&str, &Download)> {
    let all = s.downloads.iter().filter(|(id, _)| crate::models::writes_voice(id));
    all.min_by_key(|(_, d)| d.paused).filter(|_| !s.model_ready()).map(|(id, d)| (id.as_str(), d))
}

fn lead(l: &Look, name: &str, size: Option<u64>, about: &str, go: Option<El>, under: Option<El>) -> El {
    let t = &l.t;
    let mut big = theme::title();
    if !t.ruled() {
        big.size *= 0.86;
    }
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            row()
                .key("name")
                .w_full()
                .gap(12.0)
                .center_y()
                .child(text(name).key("n").font(big).color(t.ink).min_w(0.0).shrink().truncate().help_when_truncated(name))
                .children(size.map(|mb| text(megabytes(mb)).key("size").font(theme::number()).color(t.muted))),
        )
        .child(text(about).key("about").font(theme::body()).color(t.muted).wrap().max_w(600.0));
    let narrow = l.width < 640.0;
    let top = if narrow { col().gap(14.0).items_start().child(words.w_full()) } else { row().gap(28.0).center_y().child(words) };
    panel(l).key("lead").child(col().key("in").w_full().px(t.inset).py(16.0).gap(14.0).child(top.key("top").w_full().children(go)).children(under))
}

// ---- Le tableau ----

/// Largeurs des colonnes de chiffres et de mots ; le nom prend le reste.
struct Columns {
    size: f32,
    speed: f32,
    precision: f32,
    languages: f32,
    action: f32,
}

const GAP: f32 = 16.0;

/// Contraste agrandit les textes : les colonnes suivent.
fn scale(l: &Look) -> f32 {
    if l.t.style == Style::Contraste { 1.12 } else { 1.0 }
}

/// `None` : trop étroit pour un tableau, les repères passent sous le nom.
fn columns(l: &Look) -> Option<Columns> {
    let k = scale(l);
    let c = Columns { size: 52.0 * k, speed: 92.0 * k, precision: 76.0 * k, languages: 78.0 * k, action: 98.0 };
    let room = (l.width - pad(l) * 2.0).min(MEASURE) - l.t.inset * 2.0;
    let name = room - (c.size + c.speed + c.precision + c.languages + c.action + GAP * 5.0);
    (name >= 170.0 * k).then_some(c)
}

fn compare(s: &Ui, l: &Look) -> El {
    // L'ordre ne dépend pas de ce qui est installé : les lignes ne sautent pas.
    let suggested = SUGGESTED.iter().filter_map(|id| s.catalog.iter().find(|m| m.info.id == *id));
    let others = s.catalog.iter().filter(|m| !SUGGESTED.contains(&m.info.id.as_str()));
    let c = columns(l);
    let rows = suggested.chain(others).enumerate().map(|(i, m)| {
        let r = match &c {
            Some(c) => line(s, l, c, m),
            None => stacked(s, l, m, true),
        };
        let rule = (i > 0 || c.is_some()).then(|| el().key("rule").w_full().h(l.t.edge.min(1.0)).fill(l.t.line));
        col().key(m.info.id.clone()).w_full().children(rule).child(r)
    });
    let table = panel(l).key("table").role("table").label("Comparaison des modèles").children(c.as_ref().map(|c| header(l, c))).children(rows);
    section(l, "compare", "Comparer", "Vitesse et précision sont des repères, pas des mesures.", None, table)
}

fn header(l: &Look, c: &Columns) -> El {
    let h = |key: &'static str, name: &'static str| text(name).key(key).role("columnheader").font(theme::small()).color(l.t.muted);
    row()
        .key("header")
        .role("row")
        .w_full()
        .px(l.t.inset)
        .py(8.0)
        .gap(GAP)
        .center_y()
        .child(h("name", "Modèle").grow(1.0).min_w(0.0))
        .child(h("speed", "Vitesse").w(c.speed))
        .child(h("precision", "Précision").w(c.precision))
        .child(h("languages", "Langues").w(c.languages))
        .child(h("size", "Taille").w(c.size).align(rune::Align::End))
        .child(el().key("action").w(c.action))
}

fn line(s: &Ui, l: &Look, c: &Columns, m: &CatalogEntry) -> El {
    let t = &l.t;
    let i = &m.info;
    let f = facts(&i.id);
    let cells = row()
        .key("cells")
        .w_full()
        .gap(GAP)
        .center_y()
        .child(
            col()
                .key("name")
                .role("cell")
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(name(l, m, false).flex_wrap())
                .child(text(if active(s, m) { in_use(i) } else { f.fit }).key("fit").font(theme::small()).color(t.muted).wrap()),
        )
        .child(level(l, "speed", f.speed).role("cell").w(c.speed))
        .child(level(l, "precision", f.precision).role("cell").w(c.precision))
        .child(text(f.languages).key("languages").role("cell").font(theme::small()).color(t.ink).w(c.languages))
        .child(text(megabytes(i.size_mb)).key("size").role("cell").font(theme::number()).color(t.ink).w(c.size).align(rune::Align::End))
        .child(row().key("action").role("cell").w(c.action).justify_end().children(control(s, l, m)));
    col().key("line").role("row").w_full().px(t.inset).py(11.0).gap(10.0).child(cells).children(running(s, l, m))
}

/// Le mot, et cinq crans dessous pour comparer d'un coup d'œil.
fn level(l: &Look, key: &'static str, (rank, word): Level) -> El {
    let t = &l.t;
    // Sur les bords foncés de Contraste, un cran vide passerait pour plein.
    let off = if t.style == Style::Net { t.line } else { t.fine };
    let notch = |i: u8, n: u8| el().key(i.to_string()).size(11.0, 4.0).radius(if t.ruled() { 0.0 } else { 1.0 }).fill(if i <= n { t.ink } else { off });
    col()
        .key(key)
        .gap(5.0)
        .child(text(word).key("word").font(theme::small()).color(if rank.is_some() { t.ink } else { t.muted }).wrap())
        .children(rank.map(|n| row().key("notches").a11y_hidden().gap(2.0).children((1..=5).map(|i| notch(i, n)))))
}

fn name(l: &Look, m: &CatalogEntry, size: bool) -> El {
    let t = &l.t;
    row()
        .key("title")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(m.info.name.clone()).key("n").font(theme::label()).color(t.ink).min_w(0.0).shrink().truncate().help_when_truncated(m.info.name.clone()))
        .children(size.then(|| text(megabytes(m.info.size_mb)).key("size").font(theme::number()).color(t.muted)))
        .children((m.info.id == SUGGESTED[0]).then(|| badge(l, "advised", "Conseillé", false)))
}

/// Une ligne de modèle pour les listes courtes (accueil, introduction).
pub fn model(s: &Ui, l: &Look, m: &CatalogEntry) -> El {
    stacked(s, l, m, false)
}

/// Nom, taille et phrase à gauche, le geste à droite. `compared` : avec les
/// repères du tableau dessous.
fn stacked(s: &Ui, l: &Look, m: &CatalogEntry, compared: bool) -> El {
    let t = &l.t;
    let f = facts(&m.info.id);
    let k = scale(l);
    let about = if compared && active(s, m) { in_use(&m.info) } else if compared || m.info.description.is_empty() { f.fit } else { &m.info.description };
    let pair = |key: &'static str, label: &'static str, v: Level| {
        row().key(key).gap(10.0).items_start().child(text(label).key("label").font(theme::small()).color(t.muted)).child(level(l, "level", v).grow(1.0).min_w(0.0))
    };
    col()
        .w_full()
        .px(t.inset)
        .py(13.0)
        .gap(10.0)
        .child(
            row()
                .key("head")
                .w_full()
                .gap(20.0)
                .center_y()
                .child(
                    col()
                        .key("about")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(name(l, m, true))
                        .child(text(about).key("desc").font(theme::small()).color(t.muted).wrap()),
                )
                .children(control(s, l, m)),
        )
        .children(compared.then(|| {
            row()
                .key("facts")
                .w_full()
                .gap(24.0)
                .flex_wrap()
                .child(pair("speed", "Vitesse", f.speed).w(150.0 * k))
                .child(pair("precision", "Précision", f.precision).w(154.0 * k))
                .child(text(f.languages).key("languages").font(theme::small()).color(t.ink))
        }))
        .children(running(s, l, m))
}

fn active(s: &Ui, m: &CatalogEntry) -> bool {
    m.installed && s.s.model_name == m.info.id
}

/// Actif, utiliser ou télécharger. Rien pendant un téléchargement : la barre
/// dessous porte ses propres boutons.
fn control(s: &Ui, l: &Look, m: &CatalogEntry) -> Option<El> {
    let t = &l.t;
    let i = &m.info;
    let (id, repo) = (i.id.clone(), i.repo.clone());
    if active(s, m) {
        return Some(
            row()
                .key("active")
                .h(28.0)
                .gap(6.0)
                .center_y()
                .child(glyph(&icons::CHECK, 16.0, t.accent))
                .child(text("Actif").key("t").font(theme::strong()).color(t.accent)),
        );
    }
    if m.installed {
        return Some(button(&l.k, "use", "Utiliser", ButtonVariant::Neutral, move |s, _| choose(s, &id)).label(format!("Utiliser {}", i.name)).fill(t.raised));
    }
    if let Some(d) = s.downloads.get(&i.id) {
        let on_top = arriving(s).is_some_and(|(id, _)| id == i.id);
        return (s.page == super::Page::Models && on_top).then(|| text(percent(d)).key("percent").font(theme::number()).color(t.muted));
    }
    Some(get(l, &i.name, repo, id))
}

/// Moins appuyé que « Utiliser » : il y en a un par ligne.
fn get(l: &Look, name: &str, repo: String, id: String) -> El {
    button(&l.k, "get", "Télécharger", ButtonVariant::Ghost, move |s, _| s.download(repo.clone(), id.clone())).label(format!("Télécharger {name}")).border(1.0, l.t.line)
}

fn choose(s: &mut Ui, id: &str) {
    if let Some(c) = s.ctl.clone() {
        let r = c.set_model(id);
        s.try_or_say(r);
    }
}

// ---- Téléchargement ----

/// La barre de ce modèle, sauf si elle est déjà en haut de la page.
fn running(s: &Ui, l: &Look, m: &CatalogEntry) -> Option<El> {
    let on_top = s.page == super::Page::Models && arriving(s).is_some_and(|(id, _)| id == m.info.id);
    s.downloads.get(&m.info.id).filter(|_| !on_top).map(|d| progress(l, d, &m.info.id))
}

fn percent(d: &Download) -> String {
    if d.total == 0 { "Connexion…".into() } else { format!("{} %", d.done * 100 / d.total) }
}

pub fn progress(l: &Look, d: &Download, id: &str) -> El {
    let f = if d.total > 0 { d.done as f32 / d.total as f32 } else { 0.0 };
    col()
        .key("progress")
        .w_full()
        .gap(8.0)
        .child(Progress::new(Some(f)).height(4.0).color(if d.paused { l.t.muted } else { l.t.accent }).build(&l.k))
        .child(download_line(d, id, &l.k, l.t.muted))
}

/// « 120 Mo sur 574 Mo, 21 % », pause ou reprise, annulation.
pub fn download_line(d: &Download, id: &str, k: &Kit, muted: Color) -> El {
    let state = if d.total == 0 {
        "Connexion…".to_string()
    } else {
        let at = format!("{} sur {}, {}", bytes(d.done), bytes(d.total), percent(d));
        if d.paused { format!("En pause, {at}") } else { at }
    };
    let (again, cancel) = (id.to_string(), id.to_string());
    let repo = d.repo.clone();
    row()
        .key("download")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(text(state).key("state").font(theme::number()).color(muted).grow(1.0).min_w(0.0).shrink().truncate())
        .child(if d.paused {
            button(k, "resume", "Reprendre", ButtonVariant::Outline, move |s, _| s.download(repo.clone(), again.clone()))
        } else {
            button(k, "pause", "Pause", ButtonVariant::Ghost, |s, _| {
                if let Some(c) = &s.ctl {
                    c.pause_download();
                }
            })
        })
        .child(button(k, "cancel", "Annuler", ButtonVariant::GhostMuted, move |s, _| s.cancel_download(&cancel)))
}

// ---- Hugging Face ----

/// Pour qui sait déjà ce qu'il cherche : une ligne, qui se déplie.
fn hugging_face(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let open = s.hf_shown;
    let head = row()
        .key("toggle")
        .role("button")
        .label("Chercher un autre modèle sur Hugging Face")
        .expanded(open)
        .w_full()
        .px(t.inset)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .cursor(rune::Cursor::Pointer)
        .hover(t.hover)
        .focus_ring(2.0, -2.0, t.accent)
        .on_press(|s: &mut Ui| s.hf_shown = !s.hf_shown)
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(text("Un autre modèle ?").key("title").font(theme::label()).color(t.ink))
                .child(note(l, "why", "Cherche sur Hugging Face un modèle Whisper en .bin ou .gguf.")),
        )
        .child(glyph(if open { &icons::DOWN } else { &icons::RIGHT }, 18.0, t.muted));
    let rule = || el().key("rule").w_full().h(t.edge.min(1.0)).fill(t.line);
    let search = |s: &mut Ui| {
        // Après une panne, la même recherche doit pouvoir repartir.
        if matches!(s.hf, Some(Err(_))) {
            s.hf = None;
        }
        s.search_models();
    };
    let field = row()
        .key("field")
        .w_full()
        .px(t.inset)
        .pt(4.0)
        .pb(14.0)
        .gap(8.0)
        .center_y()
        .child(
            row().key("box").grow(1.0).min_w(0.0).max_w(420.0).child(
                TextInput::new(&s.hf_query)
                    .label("Chercher un modèle")
                    .placeholder("whisper french, distil…")
                    .leading_icon(&icons::SEARCH)
                    .on_edit(|s: &mut Ui| &mut s.hf_query)
                    .on_submit(move |s: &mut Ui, _: &mut Tx| search(s))
                    .build(&l.k)
                    .key("hf-query")
                    .grow(1.0),
            ),
        )
        .child(button(&l.k, "search", "Chercher", ButtonVariant::Neutral, move |s, _| search(s)));
    let inside = open.then(|| col().key("inside").w_full().child(field).children(results(s, l).map(|r| col().key("results").w_full().child(rule()).child(r))));
    // Repliée, la recherche ne doit pas cacher un téléchargement parti d'ici.
    let known = |id: &str| !crate::models::writes_voice(id) || s.catalog.iter().any(|m| m.info.id == id);
    let hidden = s.downloads.iter().filter(|(id, _)| !open && s.model_ready() && !known(id)).map(|(id, d)| {
        let name = text(id.clone()).key("name").font(theme::small()).color(t.ink).w_full().truncate();
        col().key(id.clone()).w_full().px(t.inset).pb(12.0).gap(6.0).child(name).child(progress(l, d, id))
    });
    panel(l).key("hf").child(head).children(hidden).children(inside)
}

fn results(s: &Ui, l: &Look) -> Option<El> {
    if s.hf_loading {
        return Some(note(l, "loading", "Recherche…").px(l.t.inset).py(18.0));
    }
    Some(match s.hf.as_ref()? {
        Err(e) => empty(l, &format!("Hugging Face ne répond pas : {e}")),
        Ok(repos) if repos.is_empty() => empty(l, "Aucun dépôt ne correspond. Essaie un mot plus court."),
        Ok(repos) => col().key("repos").w_full().children(repos.iter().take(30).map(|r| repo(s, l, r))),
    })
}

fn repo(s: &Ui, l: &Look, r: &HfRepo) -> El {
    let t = &l.t;
    let open = s.hf_open.as_deref() == Some(r.repo.as_str());
    let name = r.repo.clone();
    col()
        .key(r.repo.clone())
        .w_full()
        .child(
            row()
                .key("repo")
                .role("button")
                .label(r.repo.clone())
                .expanded(open)
                .w_full()
                .px(l.t.inset)
                .py(10.0)
                .gap(16.0)
                .center_y()
                .cursor(rune::Cursor::Pointer)
                .hover(t.hover)
                .focus_ring(2.0, -2.0, t.accent)
                .on_press(move |s: &mut Ui| {
                    if s.hf_open.as_deref() == Some(name.as_str()) {
                        s.hf_open = None;
                        return;
                    }
                    s.hf_open = Some(name.clone());
                    if !matches!(s.hf_files.get(&name), Some(Ok(_))) {
                        if let Some(c) = &s.ctl {
                            c.repo_files(name.clone());
                        }
                    }
                })
                .child(text(r.repo.clone()).key("name").font(theme::body()).color(t.ink).grow(1.0).min_w(0.0).shrink().truncate())
                .child(text(format!("{} téléchargements", thousands(r.downloads))).key("n").font(theme::number()).color(t.muted))
                .child(glyph(if open { &icons::DOWN } else { &icons::RIGHT }, 16.0, t.muted)),
        )
        .children(open.then(|| files(s, l, &r.repo)))
}

fn files(s: &Ui, l: &Look, repo: &str) -> El {
    let t = &l.t;
    let inside = match s.hf_files.get(repo) {
        None => vec![note(l, "wait", "Lecture des fichiers…")],
        Some(Err(e)) => vec![text(e.clone()).key("err").font(theme::small()).color(t.danger).wrap()],
        Some(Ok(f)) if f.is_empty() => vec![note(l, "none", "Aucun fichier compatible ici.")],
        Some(Ok(f)) => f
            .iter()
            .map(|f| {
                let (id, from) = (f.file.clone(), f.repo.clone());
                let d = s.downloads.get(&f.file);
                let here = s.catalog.iter().find(|m| m.installed && m.info.id == f.file);
                col()
                    .key(f.file.clone())
                    .w_full()
                    .gap(6.0)
                    .child(
                        row()
                            .key("file")
                            .w_full()
                            .gap(12.0)
                            .center_y()
                            .child(text(f.file.clone()).key("name").font(theme::small()).color(t.ink).grow(1.0).min_w(0.0).shrink().truncate())
                            .child(text(megabytes(f.size_mb)).key("size").font(theme::number()).color(t.muted))
                            .children(match here {
                                Some(m) => control(s, l, m),
                                None => d.is_none().then(|| get(l, &f.file, from, id)),
                            }),
                    )
                    .children(d.map(|d| progress(l, d, &f.file)))
            })
            .collect(),
    };
    col().key("files").w_full().pl(l.t.inset + 16.0).pr(l.t.inset).pb(12.0).gap(6.0).children(inside)
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

#[test]
fn numbers_are_grouped_by_three() {
    assert_eq!(thousands(1_234_567), "1\u{202f}234\u{202f}567");
    assert_eq!(thousands(42), "42");
}

#[test]
fn every_catalog_model_can_be_compared() {
    for m in crate::models::catalog() {
        let f = facts(&m.id);
        assert!(f.speed.0.is_some(), "{} n'a pas de repère", m.id);
        assert_ne!(f.languages, facts("inconnu").languages, "{}", m.id);
    }
}

#[test]
fn models_from_hugging_face_are_found_next_to_the_catalog() {
    let dir = std::env::temp_dir().join(format!("flash-modeles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["ggml-small.bin", "ggml-mon-francais.bin", "a-moitie.gguf.part", crate::diarize::FILE, crate::models::PILOT_FILE] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    let known: Vec<_> = crate::models::catalog().into_iter().map(|info| CatalogEntry { info, installed: true }).collect();
    let all = found(&dir, &known);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(all.iter().map(|m| m.info.name.as_str()).collect::<Vec<_>>(), ["mon-francais"]);
    assert!(all[0].installed);
}
