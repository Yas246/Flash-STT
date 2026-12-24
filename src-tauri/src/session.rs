//! Mode Session : transcription longue du son du PC (et éventuellement du
//! micro). Le texte n'est JAMAIS tapé dans l'app au focus : il est envoyé à
//! l'UI au fil de l'eau (`session-text`) puis sauvegardé en .txt.
//!
//! Découpage : l'audio s'accumule ; une tranche part en transcription dès
//! qu'elle dépasse `MIN_CHUNK` ET que le son marque une pause, ou à
//! `MAX_CHUNK` dans tous les cas (couper au milieu d'un mot est rare avec une
//! pause, inévitable sans).
//!
//! Diarisation (option) : l'audio complet et les segments horodatés sont
//! gardés ; à l'arrêt, Sortformer identifie les intervenants sur tout
//! l'audio et le .txt est réécrit par intervenant (`crate::diarize`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use tauri::Emitter;

use crate::engine::DictationEngine;
use crate::session_audio::{SessionCapture, SessionSource};
use crate::state::SystemState;
use crate::transcriber::TimedText;

const RATE: usize = 16_000;
const MIN_CHUNK: usize = 20 * RATE;
const MAX_CHUNK: usize = 30 * RATE;
/// Fenêtre (300 ms) et seuil RMS pour détecter une pause.
const CALM_WINDOW: usize = RATE * 3 / 10;
const CALM_RMS: f32 = 0.01;

struct Active {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<()>,
}

pub struct SessionManager {
    engine: Arc<DictationEngine>,
    app: tauri::AppHandle,
    dir: PathBuf,
    active: Mutex<Option<Active>>,
}

/// Diarisation demandée pour la session : modèle Sortformer + backend moteur.
pub struct DiarizeConfig {
    pub model: PathBuf,
    pub backend: String,
}

#[derive(serde::Serialize, Clone)]
pub struct SessionDone {
    pub text: String,
    pub path: String,
}

impl SessionManager {
    pub fn new(engine: Arc<DictationEngine>, app: tauri::AppHandle, dir: PathBuf) -> Self {
        Self { engine, app, dir, active: Mutex::new(None) }
    }

    pub fn dir(&self) -> &PathBuf {
        &self.dir
    }

    pub fn is_running(&self) -> bool {
        self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some()
    }

    pub fn toggle(&self, source: SessionSource, mic: String, diarize: Option<DiarizeConfig>) -> Result<(), String> {
        if self.is_running() { self.stop() } else { self.start(source, mic, diarize) }
    }

    pub fn start(&self, source: SessionSource, mic: String, diarize: Option<DiarizeConfig>) -> Result<(), String> {
        let mut active = self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if active.is_some() {
            return Ok(());
        }
        let fsm = self.engine.fsm();
        if !fsm.try_transition(SystemState::Session) {
            crate::sounds::play(crate::sounds::SoundKind::Reject);
            return Err(format!("Occupé ({})", fsm.state().as_str()));
        }
        let level_app = self.app.clone();
        let capture = match SessionCapture::start(
            source,
            mic,
            Arc::new(move |rms| {
                let _ = level_app.emit("session-level", rms);
            }),
        ) {
            Ok(c) => c,
            Err(e) => {
                fsm.force_state(SystemState::Idle, "session capture failed");
                crate::sounds::play(crate::sounds::SoundKind::Reject);
                return Err(e);
            }
        };
        crate::sounds::play(crate::sounds::SoundKind::Start);
        let _ = self.app.emit("session-state", true);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_w = Arc::clone(&stop);
        let engine = Arc::clone(&self.engine);
        let app = self.app.clone();
        let dir = self.dir.clone();
        let worker = std::thread::Builder::new()
            .name("session-worker".into())
            .spawn(move || run_session(capture, stop_w, engine, app, dir, diarize))
            .map_err(|e| format!("Thread session : {e}"))?;
        *active = Some(Active { stop, worker });
        Ok(())
    }

    /// Arrête la session : la dernière tranche est transcrite, puis le texte
    /// est sauvegardé (le worker émet `session-done`).
    pub fn stop(&self) -> Result<(), String> {
        let taken = self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if let Some(a) = taken {
            crate::sounds::play(crate::sounds::SoundKind::Stop);
            a.stop.store(true, Ordering::Relaxed);
            // Le join (transcription de la dernière tranche) se fait hors du
            // thread appelant : le raccourci / l'UI ne doivent pas geler.
            std::thread::spawn(move || {
                let _ = a.worker.join();
            });
        }
        Ok(())
    }
}

fn is_calm(buf: &[f32]) -> bool {
    if buf.len() < CALM_WINDOW {
        return false;
    }
    let tail = &buf[buf.len() - CALM_WINDOW..];
    let rms = (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).sqrt();
    rms < CALM_RMS
}

/// Doit-on envoyer la tranche courante en transcription ?
fn chunk_ready(buf: &[f32]) -> bool {
    buf.len() >= MAX_CHUNK || (buf.len() >= MIN_CHUNK && is_calm(buf))
}

/// Texte de la session au fil des tranches ; avec la diarisation, aussi
/// l'audio complet et les segments en temps absolu (ms depuis le début).
struct Accum {
    text: String,
    segments: Vec<TimedText>,
    pcm: Option<Vec<i16>>,
    offset: usize,
}

impl Accum {
    fn new(keep_audio: bool) -> Self {
        Self { text: String::new(), segments: Vec::new(), pcm: keep_audio.then(Vec::new), offset: 0 }
    }

    /// Ajoute une tranche et ses segments (relatifs à la tranche) ; retourne
    /// true si le texte a changé. L'audio avance même sans texte (tranche
    /// silencieuse ou en échec) pour garder la chronologie exacte.
    fn add(&mut self, samples: &[f32], segments: Vec<TimedText>) -> bool {
        let base = (self.offset * 1000 / RATE) as i64;
        self.offset += samples.len();
        if let Some(pcm) = self.pcm.as_mut() {
            pcm.extend(samples.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
        }
        let mut changed = false;
        for mut s in segments {
            let t = s.text.trim().to_string();
            if t.is_empty() {
                continue;
            }
            if !self.text.is_empty() {
                self.text.push(' ');
            }
            self.text.push_str(&t);
            s.text = t;
            s.t0_ms += base;
            s.t1_ms += base;
            self.segments.push(s);
            changed = true;
        }
        changed
    }
}

fn run_session(
    capture: SessionCapture,
    stop: Arc<AtomicBool>,
    engine: Arc<DictationEngine>,
    app: tauri::AppHandle,
    dir: PathBuf,
    diarize: Option<DiarizeConfig>,
) {
    let mut acc = Accum::new(diarize.is_some());
    let mut buf: Vec<f32> = Vec::new();
    let process = |samples: &[f32], acc: &mut Accum| {
        let segments = match engine.transcribe_chunk(samples) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("session : tranche non transcrite : {e}");
                let _ = app.emit("error", format!("Session : {e}"));
                Vec::new()
            }
        };
        if acc.add(samples, segments) {
            let _ = app.emit("session-text", acc.text.clone());
        }
    };

    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        buf.extend(capture.take());
        if chunk_ready(&buf) {
            let chunk = std::mem::take(&mut buf);
            process(&chunk, &mut acc);
        }
    }
    buf.extend(capture.stop());
    process(&buf, &mut acc);

    // Texte brut sauvegardé AVANT la diarisation : même si elle échoue ou
    // plante, la session n'est jamais perdue.
    let mut text = acc.text.clone();
    let path = save(&dir, &text);
    if let (Some(cfg), Some(pcm), Some(p)) = (diarize.as_ref(), acc.pcm.take(), path.as_ref()) {
        if let Some(labeled) = diarize_text(cfg, pcm, &acc.segments, &app) {
            match std::fs::write(p, &labeled) {
                Ok(()) => text = labeled,
                Err(e) => log::warn!("session : réécriture par intervenant impossible : {e}"),
            }
        }
    }
    engine.fsm().force_state(SystemState::Idle, "session ended");
    let _ = app.emit("session-state", false);
    if !text.is_empty() {
        crate::sounds::play(crate::sounds::SoundKind::Done);
    }
    let _ = app.emit(
        "session-done",
        SessionDone { text, path: path.map(|p| p.display().to_string()).unwrap_or_default() },
    );
}

/// Identifie les intervenants sur tout l'audio de la session et retourne le
/// texte par intervenant (None : échec, ou personne n'a été détecté).
fn diarize_text(
    cfg: &DiarizeConfig,
    pcm: Vec<i16>,
    segments: &[TimedText],
    app: &tauri::AppHandle,
) -> Option<String> {
    if segments.is_empty() {
        return None;
    }
    let _ = app.emit("session-diarizing", true);
    let started = std::time::Instant::now();
    let audio: Vec<f32> = pcm.iter().map(|&s| f32::from(s) / 32768.0).collect();
    drop(pcm);
    match crate::diarize::run(&cfg.model, &audio, &cfg.backend) {
        Ok(turns) if !turns.is_empty() => {
            let mut ids: Vec<i32> = turns.iter().map(|t| t.speaker).collect();
            ids.sort_unstable();
            ids.dedup();
            log::info!(
                "diarisation : {} intervenant(s), {} tours de parole, {:.1} s",
                ids.len(),
                turns.len(),
                started.elapsed().as_secs_f32()
            );
            Some(crate::diarize::label(segments, &turns))
        }
        Ok(_) => {
            log::info!("diarisation : aucun tour de parole détecté");
            None
        }
        Err(e) => {
            log::warn!("diarisation impossible : {e}");
            let _ = app.emit("session-error", format!("Intervenants non identifiés : {e}"));
            None
        }
    }
}

/// Sauvegarde le texte dans `dir/session-AAAA-MM-JJ_HH-MM-SS.txt`.
fn save(dir: &PathBuf, text: &str) -> Option<PathBuf> {
    if text.trim().is_empty() {
        return None;
    }
    let path = dir.join(format!("session-{}.txt", local_stamp()));
    let res = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, text));
    match res {
        Ok(()) => Some(path),
        Err(e) => {
            log::warn!("session : sauvegarde impossible ({}) : {e}", path.display());
            None
        }
    }
}

/// Session enregistrée, pour la liste de la page Sessions.
#[derive(Debug, serde::Serialize)]
pub struct SessionEntry {
    /// Nom du fichier : `session-AAAA-MM-JJ_HH-MM-SS.txt`.
    pub name: String,
    pub words: usize,
    /// Intervenants distincts (0 : session sans diarisation).
    pub speakers: usize,
    /// Début du texte, sans les étiquettes « [03:12] Intervenant N : ».
    pub preview: String,
}

/// Nom de fichier de session valide (et rien d'autre : pas de chemin).
pub fn is_session_file_name(name: &str) -> bool {
    name.starts_with("session-")
        && name.ends_with(".txt")
        && !name.contains(['/', '\\', ':'])
        && !name.contains("..")
}

/// Sépare l'étiquette d'un paragraphe « [03:12] Intervenant 2 : texte »
/// (horodatage et intervenant facultatifs) : (numéro d'intervenant, texte).
fn split_label(line: &str) -> (Option<u32>, &str) {
    let mut rest = line.trim_start();
    if let Some(inner) = rest.strip_prefix('[') {
        if let Some((ts, after)) = inner.split_once("] ") {
            if !ts.is_empty() && ts.chars().all(|c| c.is_ascii_digit() || c == ':') {
                rest = after;
            }
        }
    }
    if let Some((num, text)) = rest.strip_prefix("Intervenant ").and_then(|a| a.split_once(" : ")) {
        if let Ok(n) = num.parse() {
            return (Some(n), text);
        }
    }
    (None, rest)
}

/// Résumé d'une session enregistrée (mots, intervenants, aperçu).
pub fn summarize(name: String, text: &str) -> SessionEntry {
    const PREVIEW_CHARS: usize = 240;
    let mut speakers: Vec<u32> = Vec::new();
    let mut words = 0;
    let mut preview = String::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (n, body) = split_label(line);
        if let Some(n) = n.filter(|n| !speakers.contains(n)) {
            speakers.push(n);
        }
        words += body.split_whitespace().count();
        if preview.chars().count() < PREVIEW_CHARS {
            if !preview.is_empty() {
                preview.push(' ');
            }
            preview.push_str(body.trim());
        }
    }
    let preview = preview.chars().take(PREVIEW_CHARS).collect();
    SessionEntry { name, words, speakers: speakers.len(), preview }
}

/// Sessions enregistrées dans `dir`, les plus récentes d'abord.
pub fn list(dir: &std::path::Path) -> std::io::Result<Vec<SessionEntry>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out: Vec<SessionEntry> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| is_session_file_name(name))
        .filter_map(|name| {
            let text = std::fs::read_to_string(dir.join(&name)).ok()?;
            Some(summarize(name, &text))
        })
        .collect();
    // L'horodatage du nom se trie comme la date.
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

/// Horodatage local AAAA-MM-JJ_HH-MM-SS (API Windows, sans dépendance).
pub(crate) fn local_stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_waits_for_min_length() {
        assert!(!chunk_ready(&vec![0.0; MIN_CHUNK - 1]));
    }

    #[test]
    fn chunk_cuts_on_pause_after_min_length() {
        let mut b = vec![0.3; MIN_CHUNK];
        assert!(!chunk_ready(&b), "pas de pause : on attend");
        b.extend(vec![0.0; CALM_WINDOW]);
        assert!(chunk_ready(&b), "pause après 20 s : on coupe");
    }

    #[test]
    fn chunk_forced_at_max_length() {
        assert!(chunk_ready(&vec![0.3; MAX_CHUNK]));
    }

    #[test]
    fn accum_shifts_segments_to_session_time() {
        let mut acc = Accum::new(true);
        let seg = |t0, t1, text: &str| TimedText { t0_ms: t0, t1_ms: t1, text: text.into() };
        assert!(acc.add(&vec![0.0; 2 * RATE], vec![seg(0, 1_500, " Un. ")]));
        // Tranche sans texte : la chronologie avance quand même.
        assert!(!acc.add(&vec![0.0; RATE], Vec::new()));
        assert!(acc.add(&vec![0.0; RATE], vec![seg(200, 900, "Deux.")]));
        assert_eq!(acc.text, "Un. Deux.");
        assert_eq!(acc.segments[0], seg(0, 1_500, "Un."));
        assert_eq!(acc.segments[1], seg(3_200, 3_900, "Deux."));
        assert_eq!(acc.pcm.as_ref().map(Vec::len), Some(4 * RATE));
    }

    #[test]
    fn accum_keeps_no_audio_without_diarization() {
        let mut acc = Accum::new(false);
        acc.add(&vec![0.0; RATE], Vec::new());
        assert!(acc.pcm.is_none());
    }

    #[test]
    fn stamp_format() {
        let s = local_stamp();
        assert_eq!(s.len(), 19, "{s}");
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[10..11], "_");
    }

    #[test]
    fn session_file_names_reject_paths() {
        assert!(is_session_file_name("session-2026-12-20_15-25-35.txt"));
        assert!(!is_session_file_name("..\\session-x.txt"));
        assert!(!is_session_file_name("session-../../x.txt"));
        assert!(!is_session_file_name("C:session-x.txt"));
        assert!(!is_session_file_name("session-x.txt/../y.txt"));
        assert!(!is_session_file_name("notes.txt"));
    }

    #[test]
    fn summarize_diarized_session() {
        let text = "[00:00] Intervenant 1 : Bonjour à tous.\n\n[00:42] Intervenant 2 : Salut.\n\n[1:02:03] Intervenant 1 : Fin.";
        let e = summarize("session-a.txt".into(), text);
        assert_eq!(e.words, 5);
        assert_eq!(e.speakers, 2);
        assert_eq!(e.preview, "Bonjour à tous. Salut. Fin.");
    }

    #[test]
    fn summarize_plain_and_old_format_sessions() {
        // Sans diarisation : texte brut ; ancien format : sans horodatage.
        let plain = summarize("s.txt".into(), "[musique] Un deux trois.");
        assert_eq!((plain.words, plain.speakers), (4, 0));
        assert_eq!(plain.preview, "[musique] Un deux trois.");
        let old = summarize("s.txt".into(), "Intervenant 3 : Oui.\n\nIntervenant 1 : Non.");
        assert_eq!((old.words, old.speakers), (2, 2));
    }

    #[test]
    fn summarize_preview_is_bounded() {
        let long = "mot ".repeat(500);
        assert_eq!(summarize("s.txt".into(), &long).preview.chars().count(), 240);
    }

    #[test]
    fn list_sorts_newest_first_and_ignores_other_files() {
        let dir = std::env::temp_dir().join(format!("fstt_sessions_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("session-2026-12-19_10-00-00.txt"), "Hier.").unwrap();
        std::fs::write(dir.join("session-2026-12-20_09-00-00.txt"), "Aujourd'hui.").unwrap();
        std::fs::write(dir.join("autre.txt"), "x").unwrap();
        let names: Vec<String> = list(&dir).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["session-2026-12-20_09-00-00.txt", "session-2026-12-19_10-00-00.txt"]);
        std::fs::remove_dir_all(&dir).ok();
        assert!(list(&dir).unwrap().is_empty(), "dossier absent : liste vide, pas d'erreur");
    }
}
