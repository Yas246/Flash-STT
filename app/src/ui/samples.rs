//! États de démonstration pour les captures (`--snap … --scene …`) et les
//! tests : données réalistes, longues et mal rangées. Jamais chargés dans
//! l'app réelle.

use std::time::{Duration, Instant};

use super::stage::Wave;
use super::welcome::Welcome;
use super::{Confirm, Download, FileJob, Page, Tab, Toast, Ui};
use crate::history::HistoryEntry;
use crate::models::{HfFile, HfRepo};
use crate::platform::Local;
use crate::session::SessionEntry;
use crate::state::SystemState;

fn base(s: &mut Ui) {
    s.today = Local { year: 2026, month: 12, day: 26, hour: 15, minute: 4, second: 0 };
    s.s.theme = std::env::var("FLASH_THEME").unwrap_or_else(|_| "dark".into());
    if let Ok(a) = std::env::var("FLASH_LOOK") {
        s.s.look = a;
    }
    if let Ok(a) = std::env::var("FLASH_ACCENT") {
        s.s.accent = a;
    }
    for id in ["ggml-large-v3-turbo-q5_0.bin", "ggml-small.bin"] {
        if let Some(m) = s.catalog.iter_mut().find(|m| m.info.id == id) {
            m.installed = true;
        }
    }
    let rows = [
        ("Salut Aïcha, je te confirme la livraison de vendredi. On passe à 14 h, préviens le gardien pour la barrière.", "2026-12-26 13:42", 6400, "ggml-large-v3-turbo-q5_0.bin"),
        ("ok", "2026-12-26 13:40", 700, "ggml-large-v3-turbo-q5_0.bin"),
        ("Compte rendu de la réunion : le client valide la maquette mais demande que le bouton de paiement soit visible sans défiler. Kossi s'en occupe avant mardi, puis on renvoie une version complète avec les textes définitifs, les photos de l'atelier et la page de contact corrigée. Il faut aussi vérifier les prix en francs CFA, la version anglaise n'est pas à jour et le numéro WhatsApp est toujours l'ancien.", "2026-12-26 09:15", 48200, "ggml-large-v3-turbo-q5_0.bin"),
        ("git commit -m \"corrige l'encodage des accents (é, è, ç, œ) dans l'export CSV\"", "2026-12-25 18:03", 5100, "ggml-small.bin"),
        ("Rappelle-moi d'acheter du pain, des œufs et 2 kg de riz. 🎉", "2026-12-25 10:31", 3900, "ggml-small.bin"),
        ("https://exemple.org/un/lien/vraiment/tres/long/sans/aucun/espace/pour/voir/si/la/mise/en/page/tient/le/coup?ref=dictee&x=1234567890", "2026-12-21 08:20", 2100, "nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf"),
    ];
    s.history = rows
        .iter()
        .enumerate()
        .map(|(i, (text, at, ms, model))| HistoryEntry { id: i as i64 + 1, text: text.to_string(), created_at: at.to_string(), duration_ms: *ms, model: model.to_string() })
        .collect();
    s.sessions = [
        ("session-2026-12-26_10-02-11.txt", 4213, 3, "Bon, on commence. Tout le monde a reçu l'ordre du jour ? Alors premier point, le calendrier de janvier : la salle est prise le 12, il faut décaler la formation d'une semaine."),
        ("session-2026-12-22_14-30-00.txt", 87, 0, "Test du micro, un deux, un deux."),
        ("session-2025-05-01_08-05-59.txt", 12890, 8, "Aujourd'hui nous allons parler de la photosynthèse et de ses étapes."),
    ]
    .map(|(name, words, speakers, preview)| SessionEntry { name: name.into(), words, speakers, preview: preview.into() })
    .to_vec();
    s.devices = vec!["Micro interne".into(), "Jabra Evolve2 65 (casque Bluetooth, profil mains libres)".into()];
    s.collect = crate::collect::Stats { count: 128, seconds: 2710.0, bytes: 86_000_000 };
    s.s.collect_contributor = "k7f2q9".into();
}

fn home(s: &mut Ui) {
    base(s);
}
/// Modèle prêt, encore rien dicté.
fn fresh(s: &mut Ui) {
    base(s);
    s.history.clear();
}
fn drop(s: &mut Ui) {
    base(s);
    s.dropping = true;
}
/// Une longue dernière dictée, pendant une session.
fn long(s: &mut Ui) {
    base(s);
    s.history.drain(..2);
    s.state = SystemState::Session;
}
fn recording(s: &mut Ui) {
    base(s);
    s.state = SystemState::Recording;
    s.wave = Wave::sample(18);
}
fn preview(s: &mut Ui) {
    recording(s);
    s.wave = Wave::sample(9);
    s.preview = "Salut Aïcha, je te confirme la livraison de vendredi, on passe".into();
}
fn meter(s: &mut Ui) {
    preview(s);
    s.s.meter_style = "bar".into();
}
fn writing(s: &mut Ui) {
    base(s);
    s.state = SystemState::Transcribing;
}
fn paused(s: &mut Ui) {
    base(s);
    s.state = SystemState::Paused;
    s.can_type = false;
}
fn first(s: &mut Ui) {
    base(s);
    s.history.clear();
    s.catalog.iter_mut().for_each(|m| m.installed = false);
}
fn downloading(s: &mut Ui) {
    first(s);
    s.downloads.insert(s.s.model_name.clone(), Download { done: 217_000_000, total: 574_000_000, paused: false, repo: String::new() });
}
fn welcome_look(s: &mut Ui) {
    first(s);
    s.welcome = Some(Welcome::default());
}
fn welcome(s: &mut Ui) {
    first(s);
    s.welcome = Some(Welcome { looked: true, ..Welcome::default() });
}
fn welcome_models(s: &mut Ui) {
    welcome(s);
    s.welcome = Some(Welcome { looked: true, choosing: true, ..Welcome::default() });
}
fn welcome_mic(s: &mut Ui) {
    downloading(s);
    s.welcome = Some(Welcome { looked: true, begun: true, ..Welcome::default() });
}
fn welcome_hello(s: &mut Ui) {
    downloading(s);
    s.probe = Wave::sample(12);
    s.welcome = Some(Welcome { looked: true, begun: true, listening: Some(Instant::now()), ..Welcome::default() });
}
fn welcome_deaf(s: &mut Ui) {
    welcome_hello(s);
    s.probe = Wave::default();
    s.welcome = Some(Welcome { looked: true, begun: true, listening: Instant::now().checked_sub(Duration::from_secs(9)), ..Welcome::default() });
}
fn welcome_key(s: &mut Ui) {
    downloading(s);
    s.welcome = Some(Welcome { looked: true, begun: true, heard: true, ..Welcome::default() });
}
fn welcome_type(s: &mut Ui) {
    downloading(s);
    s.can_type = false;
    s.welcome = Some(Welcome { looked: true, begun: true, heard: true, presses: 2, ..Welcome::default() });
}
fn welcome_drag(s: &mut Ui) {
    welcome_type(s);
    s.to_drag = Some("/Applications/Flash STT.app".into());
    if let Some(w) = &mut s.welcome {
        w.asked = true;
    }
}
fn welcome_wait(s: &mut Ui) {
    welcome_type(s);
    s.can_type = true;
}
fn learnt() -> Welcome {
    Welcome { looked: true, begun: true, heard: true, presses: 2, ..Welcome::default() }
}
fn welcome_say(s: &mut Ui) {
    base(s);
    s.history.clear();
    s.state = SystemState::Recording;
    s.wave = Wave::sample(14);
    s.preview = "Bonjour, c'est ma première".into();
    s.welcome = Some(learnt());
}
fn welcome_said(s: &mut Ui) {
    welcome_say(s);
    s.state = SystemState::Idle;
    s.welcome = Some(Welcome { said: Some("Bonjour, c'est ma première phrase et je suis assis dans la cuisine avec un café.".into()), ..learnt() });
}
fn welcome_order(s: &mut Ui) {
    welcome_said(s);
    let said = s.welcome.take().and_then(|w| w.said);
    s.welcome = Some(Welcome { said, kept: true, ..learnt() });
}
fn welcome_start(s: &mut Ui) {
    welcome_order(s);
    if let Some(w) = &mut s.welcome {
        w.opened = Some("Calculatrice".into());
    }
}
fn welcome_end(s: &mut Ui) {
    welcome_start(s);
    s.autostart = true;
}
fn file(s: &mut Ui) {
    base(s);
    s.file = FileJob::Done {
        name: "Entretien Mme Adjovi, version finale (2).m4a".into(),
        text: "Je suis arrivée à Cotonou en 1984. Mon père tenait une petite imprimerie près du marché, et c'est là que j'ai appris à lire, en triant les lettres de plomb. On travaillait tard, surtout avant la rentrée des classes.".into(),
    };
    s.toast = Some(Toast { text: crate::platform::TYPING_BLOCKED.into(), bad: true, until: Instant::now() + Duration::from_secs(600) });
}
fn file_failed(s: &mut Ui) {
    base(s);
    s.file = FileJob::Failed { name: "VID_20261224_vacances.mkv".into(), why: "Ce fichier ne contient pas de son lisible.".into() };
}
fn history(s: &mut Ui) {
    base(s);
    s.page = Page::History;
}
fn history_empty(s: &mut Ui) {
    first(s);
    s.page = Page::History;
}
/// Trois cents dictées en désordre : une fenêtre pleine, et le plafond.
fn history_full(s: &mut Ui) {
    history(s);
    let few = std::mem::take(&mut s.history);
    for i in 0..300_i64 {
        let mut e = few[i as usize % few.len()].clone();
        e.id = 1000 - i;
        e.created_at = format!("2026-12-{:02} {:02}:{:02}", 26 - i / 14, 20 - i % 14, (i * 37) % 60);
        if i % 9 == 4 {
            e.text = format!("Note {i}.\n\n") + &(e.text + " ").repeat(25);
            e.duration_ms = 754_000;
        }
        s.history.push(e);
    }
}
fn history_open(s: &mut Ui) {
    history(s);
    s.expanded = Some(3);
}
fn history_link(s: &mut Ui) {
    history(s);
    s.expanded = Some(6);
}
fn history_delete(s: &mut Ui) {
    history_open(s);
    s.deleting = Some(3);
}
fn history_search(s: &mut Ui) {
    history_full(s);
    s.query = rune::TextEdit::new("numero whats");
    s.history.retain(|e| crate::history::normalize(&e.text).contains("numero whats"));
}
fn history_none(s: &mut Ui) {
    history(s);
    s.query = rune::TextEdit::new("facture de plomberie");
    s.history.clear();
}
fn clear(s: &mut Ui) {
    history(s);
    s.confirm = Some(Confirm::ClearHistory);
}
fn sessions(s: &mut Ui) {
    base(s);
    s.page = Page::Sessions;
}
fn session(s: &mut Ui) {
    sessions(s);
    s.state = SystemState::Session;
    s.wave = Wave::sample(120);
    s.session.running = true;
    s.session.started = Instant::now().checked_sub(Duration::from_secs(754));
    s.session.text = "Bon, on commence. Tout le monde a reçu l'ordre du jour ? Alors premier point, le calendrier de janvier : la salle est prise le 12, il faut décaler la formation d'une semaine.\n\nDeuxième point, le budget. On a dépensé un peu plus que prévu sur le transport, mais on reste dans l'enveloppe.".into();
}
/// Trois voix, des prises de parole courtes et une très longue.
const MEETING: &str = "[00:00] Intervenant 1 : Bon, on commence. Tout le monde a reçu l'ordre du jour ? Alors premier point, le calendrier de janvier : la salle est prise le 12, il faut décaler la formation d'une semaine.\n\n[00:14] Intervenant 2 : Oui.\n\n[00:16] Intervenant 3 : Moi ça me va, mais il faut prévenir l'équipe de Porto-Novo avant ce soir, parce que les billets de bus sont déjà réservés. J'ai regardé, on peut encore les échanger sans frais jusqu'à demain midi. Après, c'est perdu. Il y a aussi la question des repas : on avait compté quinze personnes, et maintenant on est plutôt vingt-deux. Kossi m'a dit que le traiteur pouvait suivre, à condition de le savoir quarante-huit heures avant. Je propose qu'on fixe la liste aujourd'hui et qu'on n'y touche plus. Sinon on refait la même erreur qu'en octobre, avec des gens qui arrivent et rien à leur donner. Voilà, c'est tout pour moi.\n\n[01:12:40] Intervenant 1 : D'accord. Deuxième point, le budget. On a dépensé un peu plus que prévu sur le transport, mais on reste dans l'enveloppe.";

fn session_past(s: &mut Ui) {
    sessions(s);
    s.session_open = Some((s.sessions[0].name.clone(), MEETING.into()));
}
fn session_done(s: &mut Ui) {
    sessions(s);
    let name = "session-2026-12-26_15-04-00.txt";
    let text = "Aujourd'hui nous allons parler de la photosynthèse et de ses étapes. La plante capte la lumière avec la chlorophylle, dans les feuilles. Cette énergie sert à casser l'eau, et c'est de là que vient l'oxygène qu'on respire. Ensuite vient la deuxième étape, qui peut se passer dans le noir : le gaz carbonique est assemblé en sucres. Notez bien les deux mots, phase claire et phase sombre, ils tombent à l'examen. Quelqu'un peut me dire pourquoi les feuilles sont vertes ? Parce qu'elles renvoient le vert et gardent le rouge et le bleu. Très bien. On passe au schéma de la page quarante-deux, et vous le recopiez dans le cahier avec les légendes.";
    s.sessions.insert(0, SessionEntry { name: name.into(), words: text.split_whitespace().count(), speakers: 0, preview: text.chars().take(240).collect() });
    s.session.saved = Some(name.into());
    s.session.started = Some(Instant::now());
    s.session.text = text.into();
    s.session_open = Some((name.into(), text.into()));
}
fn session_voices(s: &mut Ui) {
    session(s);
    s.diarize_ready = true;
    s.s.session_diarize = true;
    s.session.diarizing = true;
}
fn session_stopping(s: &mut Ui) {
    session(s);
    s.session.stopping = true;
}
/// Disque plein : le texte n'existe plus que dans la page.
fn session_unsaved(s: &mut Ui) {
    session(s);
    s.session.running = false;
    s.state = SystemState::Idle;
}
fn session_start(s: &mut Ui) {
    session(s);
    s.session.started = Some(Instant::now());
    s.session.text.clear();
    s.wave = Wave::default();
}
fn sessions_empty(s: &mut Ui) {
    sessions(s);
    s.sessions.clear();
    s.session.error = Some("Flash STT est en pause.".into());
}
fn models(s: &mut Ui) {
    base(s);
    s.page = Page::Models;
    s.downloads.insert("nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf".into(), Download { done: 512_000_000, total: 717_000_000, paused: true, repo: String::new() });
    let repo = "bofenghuang/whisper-large-v3-french-distil-dec16-avec-un-nom-tres-long";
    s.hf = Some(Ok(vec![
        HfRepo { repo: "ggerganov/whisper.cpp".into(), downloads: 1_284_551, likes: 1200 },
        HfRepo { repo: repo.into(), downloads: 9120, likes: 31 },
    ]));
    s.downloads.insert("ggml-distil-fr.bin".into(), Download { done: 90_000_000, total: 541_000_000, paused: false, repo: repo.into() });
    s.hf_open = Some(repo.into());
    s.hf_files.insert(repo.into(), Ok(vec![HfFile { file: "ggml-model-q5_0.bin".into(), size_mb: 541, repo: repo.into() }]));
}
fn models_search(s: &mut Ui) {
    models(s);
    s.hf_shown = true;
    // Un fichier pris sur Hugging Face, devenu le modèle actif.
    let id = "whisper-large-v3-french-distil-dec16-q5_0-version-finale-2.gguf";
    let info = crate::models::ModelInfo { id: id.into(), repo: String::new(), name: id.trim_end_matches(".gguf").into(), description: String::new(), size_mb: 541, kind: "gguf" };
    s.catalog.push(crate::controller::CatalogEntry { info, installed: true });
    s.s.model_name = id.into();
}
fn models_empty(s: &mut Ui) {
    first(s);
    s.page = Page::Models;
}
fn models_first(s: &mut Ui) {
    downloading(s);
    s.page = Page::Models;
}
fn models_gone(s: &mut Ui) {
    base(s);
    s.page = Page::Models;
    s.s.model_name = "ggml-large-v3.bin".into();
}
fn tab(s: &mut Ui, t: Tab) {
    base(s);
    s.page = Page::Settings;
    s.tab = t;
}
fn hotkeys(s: &mut Ui) {
    tab(s, Tab::Dictate);
}
fn mic(s: &mut Ui) {
    tab(s, Tab::Audio);
    s.s.audio_device = "Jabra Evolve2 65 (casque Bluetooth, profil mains libres)".into();
}
fn vad(s: &mut Ui) {
    tab(s, Tab::Dictate);
    s.s.record_mode = crate::settings::RecordMode::Vad;
    s.capture = Some(super::Hotkey::Record);
}
#[cfg(target_os = "macos")]
fn pilot(s: &mut Ui) {
    tab(s, Tab::Pilot);
    s.s.pilot_door = true;
}
fn insertion(s: &mut Ui) {
    tab(s, Tab::Text);
}
fn sounds(s: &mut Ui) {
    tab(s, Tab::Audio);
}
fn look(s: &mut Ui) {
    tab(s, Tab::Look);
}
fn system(s: &mut Ui) {
    tab(s, Tab::System);
    s.autostart = true;
}
fn help(s: &mut Ui) {
    tab(s, Tab::Help);
    s.s.data_collection = true;
    s.s.log_level = "info".into();
    s.logs = vec!["[15:04:01] INFO chargement du modèle ggml-large-v3-turbo-q5_0.bin".into(), "[15:04:03] INFO modèle prêt en 1,9 s (metal)".into()];
}

pub static SCENES: &[(&str, fn(&mut Ui))] = &[
    ("home", home),
    ("fresh", fresh),
    ("drop", drop),
    ("long", long),
    ("recording", recording),
    ("preview", preview),
    ("meter", meter),
    ("writing", writing),
    ("paused", paused),
    ("first", first),
    ("downloading", downloading),
    ("welcome-look", welcome_look),
    ("welcome", welcome),
    ("welcome-models", welcome_models),
    ("welcome-mic", welcome_mic),
    ("welcome-hello", welcome_hello),
    ("welcome-deaf", welcome_deaf),
    ("welcome-key", welcome_key),
    ("welcome-type", welcome_type),
    ("welcome-drag", welcome_drag),
    ("welcome-wait", welcome_wait),
    ("welcome-say", welcome_say),
    ("welcome-said", welcome_said),
    ("welcome-order", welcome_order),
    ("welcome-start", welcome_start),
    ("welcome-end", welcome_end),
    ("file", file),
    ("file-failed", file_failed),
    ("history", history),
    ("history-empty", history_empty),
    ("history-full", history_full),
    ("history-open", history_open),
    ("history-link", history_link),
    ("history-delete", history_delete),
    ("history-search", history_search),
    ("history-none", history_none),
    ("clear", clear),
    ("sessions", sessions),
    ("session", session),
    ("session-start", session_start),
    ("session-stopping", session_stopping),
    ("session-voices", session_voices),
    ("session-unsaved", session_unsaved),
    ("session-done", session_done),
    ("session-past", session_past),
    ("sessions-empty", sessions_empty),
    ("models", models),
    ("models-search", models_search),
    ("models-empty", models_empty),
    ("models-first", models_first),
    ("models-gone", models_gone),
    ("hotkeys", hotkeys),
    ("mic", mic),
    ("insertion", insertion),
    #[cfg(target_os = "macos")]
    ("pilot", pilot),
    ("sounds", sounds),
    ("look", look),
    ("system", system),
    ("vad", vad),
    ("help", help),
];
