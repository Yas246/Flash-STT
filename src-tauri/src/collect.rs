//! Collecte de données (opt-in) pour affiner les modèles (Whisper, Nemotron)
//! sur l'accent et le vocabulaire des utilisateurs.
//!
//! Chaque dictée réussie est conservée en paire, reliée par le même nom :
//! - `audio/<id>.wav` : 16 kHz, mono, PCM 16 bits — exactement ce que le
//!   moteur a entendu (après rééchantillonnage du micro) ;
//! - `transcriptions/<id>.txt` : le texte produit par le modèle, BRUT (il
//!   sera corrigé avant l'entraînement) ;
//! - `manifest.jsonl` : une ligne par paire, au format manifeste NeMo
//!   (`audio_filepath`, `duration`, `text`) + métadonnées.
//!
//! Seules les dictées sont collectées (micro de la personne, qui a donné son
//! accord) — jamais les sessions (son du PC, d'autres voix). Rien ne quitte
//! le PC : l'utilisateur exporte un zip et le transmet lui-même.

use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

pub const RATE: u32 = 16_000;
/// En dessous, la dictée ne sert pas (clic accidentel, « euh »).
const MIN_SECONDS: f64 = 0.5;
const MANIFEST: &str = "manifest.jsonl";
const AUDIO_DIR: &str = "audio";
const TEXT_DIR: &str = "transcriptions";

/// Sérialise écritures, export et effacement (une dictée peut se terminer
/// pendant un export).
static LOCK: Mutex<()> = Mutex::new(());

/// Une dictée à conserver.
pub struct Sample<'a> {
    /// Audio 16 kHz mono, valeurs -1..1.
    pub audio: &'a [f32],
    pub text: &'a str,
    pub model: &'a str,
    pub language: &'a str,
    pub contributor: &'a str,
}

#[derive(serde::Serialize)]
struct ManifestLine<'a> {
    audio_filepath: String,
    duration: f64,
    text: &'a str,
    id: &'a str,
    text_filepath: String,
    contributor: &'a str,
    model: &'a str,
    language: &'a str,
    source: &'static str,
    created_at: String,
}

/// État de la collecte pour l'interface.
#[derive(Debug, Default, serde::Serialize)]
pub struct Stats {
    pub count: usize,
    pub seconds: f64,
    pub bytes: u64,
}

/// Enregistre une paire audio/texte et sa ligne de manifeste ; retourne son
/// identifiant (None : dictée vide ou trop courte, ignorée).
pub fn save(dir: &Path, s: &Sample) -> std::io::Result<Option<String>> {
    let text = s.text.trim();
    let duration = s.audio.len() as f64 / f64::from(RATE);
    if text.is_empty() || duration < MIN_SECONDS {
        return Ok(None);
    }
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let stamp = crate::session::local_stamp();
    let id = format!("{stamp}_{}", random_hex(3));
    std::fs::create_dir_all(dir.join(AUDIO_DIR))?;
    std::fs::create_dir_all(dir.join(TEXT_DIR))?;
    let audio_rel = format!("{AUDIO_DIR}/{id}.wav");
    let text_rel = format!("{TEXT_DIR}/{id}.txt");
    std::fs::write(dir.join(&audio_rel), crate::audio::pcm16_wav(s.audio, RATE))?;
    std::fs::write(dir.join(&text_rel), text)?;
    // Le manifeste en DERNIER : une ligne n'y apparaît que si ses deux
    // fichiers sont écrits.
    let line = ManifestLine {
        audio_filepath: audio_rel,
        duration: (duration * 1000.0).round() / 1000.0,
        text,
        id: &id,
        text_filepath: text_rel,
        contributor: s.contributor,
        model: s.model,
        language: s.language,
        source: "dictation",
        created_at: iso_local(&stamp),
    };
    let json = serde_json::to_string(&line).map_err(std::io::Error::other)?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(MANIFEST))?;
    writeln!(f, "{json}")?;
    Ok(Some(id))
}

/// Nombre de paires, durée totale et place occupée.
pub fn stats(dir: &Path) -> Stats {
    let mut st = Stats::default();
    if let Ok(manifest) = std::fs::read_to_string(dir.join(MANIFEST)) {
        for line in manifest.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                st.count += 1;
                st.seconds += v["duration"].as_f64().unwrap_or(0.0);
            }
        }
    }
    st.bytes = [dir.join(AUDIO_DIR), dir.join(TEXT_DIR)]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(|e| e.ok()?.metadata().ok())
        .map(|m| m.len())
        .sum::<u64>()
        + std::fs::metadata(dir.join(MANIFEST)).map(|m| m.len()).unwrap_or(0);
    st
}

/// Zip de toute la collecte (`audio/`, `transcriptions/`, `manifest.jsonl`)
/// vers `dest` ; retourne le nombre de paires exportées. Les WAV sont
/// stockés tels quels (l'audio se compresse mal), le texte est compressé.
pub fn export_zip(dir: &Path, dest: &Path) -> Result<usize, String> {
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;

    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let count = stats(dir).count;
    if count == 0 {
        return Err("Aucune donnée à exporter.".into());
    }
    let file = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut add = |rel: &str, opts: SimpleFileOptions| -> Result<(), String> {
        zip.start_file(rel, opts).map_err(|e| e.to_string())?;
        let mut src = std::fs::File::open(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        std::io::copy(&mut src, &mut zip).map_err(|e| format!("{rel}: {e}"))?;
        Ok(())
    };
    for (sub, opts) in [(AUDIO_DIR, stored), (TEXT_DIR, deflated)] {
        let mut names: Vec<String> = std::fs::read_dir(dir.join(sub))
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        for name in names {
            add(&format!("{sub}/{name}"), opts)?;
        }
    }
    add(MANIFEST, deflated)?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(count)
}

/// Supprime toutes les données collectées (l'identifiant est conservé).
pub fn clear(dir: &Path) -> std::io::Result<()> {
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    for sub in [AUDIO_DIR, TEXT_DIR] {
        match std::fs::remove_dir_all(dir.join(sub)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    match std::fs::remove_file(dir.join(MANIFEST)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Identifiant anonyme d'un contributeur (12 caractères hexadécimaux).
pub fn new_contributor_id() -> String {
    random_hex(6)
}

/// `bytes` octets aléatoires en hexadécimal (graine aléatoire de la std,
/// sans dépendance : suffisant pour des identifiants, pas pour de la crypto).
fn random_hex(bytes: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < bytes * 2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        h.write_u128(nanos);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(bytes * 2);
    out
}

/// « 2026-12-21_10-15-32 » → « 2026-12-21T10:15:32 » (heure locale).
fn iso_local(stamp: &str) -> String {
    match stamp.split_once('_') {
        Some((date, time)) => format!("{date}T{}", time.replace('-', ":")),
        None => stamp.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("fstt_collect_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sample<'a>(audio: &'a [f32], text: &'a str) -> Sample<'a> {
        Sample { audio, text, model: "ggml-small.bin", language: "fr", contributor: "abc123" }
    }

    #[test]
    fn saves_linked_pair_and_manifest_line() {
        let dir = tmp("save");
        let audio = vec![0.1f32; 16_000 * 2];
        let id = save(&dir, &sample(&audio, "  Bonjour Next.js  ")).unwrap().expect("paire");
        let wav = dir.join(format!("audio/{id}.wav"));
        let txt = dir.join(format!("transcriptions/{id}.txt"));
        let reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().bits_per_sample, 16);
        assert_eq!(reader.len(), 32_000);
        assert_eq!(std::fs::read_to_string(&txt).unwrap(), "Bonjour Next.js");
        let manifest = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let v: serde_json::Value = serde_json::from_str(manifest.lines().next().unwrap()).unwrap();
        assert_eq!(v["audio_filepath"], format!("audio/{id}.wav"));
        assert_eq!(v["text_filepath"], format!("transcriptions/{id}.txt"));
        assert_eq!(v["duration"], 2.0);
        assert_eq!(v["text"], "Bonjour Next.js");
        assert_eq!(v["contributor"], "abc123");
        assert_eq!(v["source"], "dictation");
        assert_eq!(v["created_at"].as_str().unwrap().len(), 19);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn skips_empty_or_too_short_dictations() {
        let dir = tmp("skip");
        assert!(save(&dir, &sample(&vec![0.1; 16_000], "   ")).unwrap().is_none());
        assert!(save(&dir, &sample(&vec![0.1; 4_000], "Oui")).unwrap().is_none());
        assert_eq!(stats(&dir).count, 0);
    }

    #[test]
    fn stats_export_and_clear() {
        let dir = tmp("export");
        let audio = vec![0.0f32; 16_000];
        let a = save(&dir, &sample(&audio, "Un.")).unwrap().unwrap();
        let b = save(&dir, &sample(&audio, "Deux.")).unwrap().unwrap();
        assert_ne!(a, b, "deux dictées dans la même seconde : noms distincts");
        let st = stats(&dir);
        assert_eq!(st.count, 2);
        assert!((st.seconds - 2.0).abs() < 1e-9);
        assert!(st.bytes > 64_000);

        let zip_path = dir.with_extension("zip");
        assert_eq!(export_zip(&dir, &zip_path).unwrap(), 2);
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(String::from).collect();
        names.sort();
        assert_eq!(names.len(), 5, "{names:?}");
        assert!(names.contains(&format!("audio/{a}.wav")));
        assert!(names.contains(&format!("transcriptions/{b}.txt")));
        assert!(names.contains(&MANIFEST.to_string()));
        let mut txt = String::new();
        std::io::Read::read_to_string(&mut zip.by_name(&format!("transcriptions/{b}.txt")).unwrap(), &mut txt).unwrap();
        assert_eq!(txt, "Deux.");
        std::fs::remove_file(&zip_path).ok();

        clear(&dir).unwrap();
        assert_eq!(stats(&dir).count, 0);
        assert_eq!(stats(&dir).bytes, 0);
        assert!(export_zip(&dir, &zip_path).is_err(), "rien à exporter");
        clear(&dir).unwrap(); // déjà vide : pas d'erreur
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ids_and_dates() {
        let id = new_contributor_id();
        assert_eq!(id.len(), 12);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(new_contributor_id(), new_contributor_id());
        assert_eq!(iso_local("2026-12-21_10-15-32"), "2026-12-21T10:15:32");
    }
}
