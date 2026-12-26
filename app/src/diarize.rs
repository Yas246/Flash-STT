//! Diarisation des sessions (« qui parle quand »).
//!
//! Nemotron 3 Diarization (NVIDIA, 8 intervenants, transcribe.cpp) tourne UNE
//! fois, à l'arrêt de la session, sur tout son audio : les numéros
//! d'intervenants restent ainsi stables du début à la fin.
//! Chaque segment de texte horodaté est ensuite attribué à l'intervenant qui
//! parle le plus pendant ce segment.

use std::path::Path;

use crate::transcriber::TimedText;

/// Nemotron 3 Diarization quantifié Q8_0 : 100 M paramètres, jusqu'à 8
/// intervenants, DER AMI 9,22 % (F16 : 9,21 %).
pub const REPO: &str = "handy-computer/Nemotron-3-Diarization-gguf";
pub const FILE: &str = "Nemotron-3-Diarization-Q8_0.gguf";
pub const SIZE_MB: u64 = 109;

/// Anciens modèles de diarisation, remplacés : supprimés au démarrage.
const LEGACY_FILES: &[&str] = &["diar_streaming_sortformer_4spk-v2.1-Q8_0.gguf"];

/// Supprime les anciens modèles de diarisation (Sortformer 4spk, 139 Mo)
/// devenus inutiles depuis le passage à Nemotron 3.
pub fn remove_legacy(model_dir: &Path) {
    for f in LEGACY_FILES {
        let p = model_dir.join(f);
        if p.exists() {
            match std::fs::remove_file(&p) {
                Ok(()) => log::info!("diarisation : ancien modèle supprimé ({f})"),
                Err(e) => log::warn!("diarisation : suppression de {f} impossible : {e}"),
            }
        }
    }
}

/// Un tour de parole : intervenant `speaker` (1 à 8) de `t0_ms` à `t1_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    pub t0_ms: i64,
    pub t1_ms: i64,
    pub speaker: i32,
}

/// Un segment sans recouvrement hérite du tour le plus proche s'il est à
/// moins de 2 s (les bornes de Whisper et de Sortformer ne coïncident pas
/// exactement) ; au-delà, il rejoint la prise de parole en cours.
const NEAREST_MAX_MS: i64 = 2_000;

/// Lance la diarisation sur tout l'audio (16 kHz mono). `backend` reprend le
/// réglage du moteur : "auto" | "cpu" | "cuda".
pub fn run(model_path: &Path, pcm: &[f32], backend: &str) -> Result<Vec<Turn>, String> {
    use transcribe_cpp::{Backend, DiarizeOptions, Model, ModelOptions};
    let options = ModelOptions {
        backend: match backend {
            "cpu" => Backend::Cpu,
            "cuda" => Backend::Cuda,
            _ => Backend::Auto,
        },
        ..Default::default()
    };
    let model = Model::load_with(model_path, &options).map_err(|e| format!("chargement : {e}"))?;
    let mut session = model.diarize_session().map_err(|e| format!("session : {e}"))?;
    let segments = session
        .run(pcm, &DiarizeOptions::default())
        .map_err(|e| format!("analyse : {e}"))?;
    Ok(segments
        .into_iter()
        .filter(|s| s.t1_ms > s.t0_ms && s.speaker_id > 0)
        .map(|s| Turn { t0_ms: s.t0_ms, t1_ms: s.t1_ms, speaker: s.speaker_id })
        .collect())
}

/// Intervenant d'un segment : celui qui parle le plus pendant [t0, t1],
/// sinon le tour le plus proche (≤ 2 s), sinon aucun.
fn speaker_of(seg: &TimedText, turns: &[Turn]) -> Option<i32> {
    let mut by_speaker: Vec<(i32, i64)> = Vec::new();
    for t in turns {
        let overlap = seg.t1_ms.min(t.t1_ms) - seg.t0_ms.max(t.t0_ms);
        if overlap > 0 {
            match by_speaker.iter_mut().find(|(s, _)| *s == t.speaker) {
                Some((_, total)) => *total += overlap,
                None => by_speaker.push((t.speaker, overlap)),
            }
        }
    }
    if let Some(&(s, _)) = by_speaker.iter().max_by_key(|(_, total)| *total) {
        return Some(s);
    }
    turns
        .iter()
        .map(|t| {
            let gap = if t.t1_ms <= seg.t0_ms { seg.t0_ms - t.t1_ms } else { t.t0_ms - seg.t1_ms };
            (gap, t.speaker)
        })
        .filter(|(gap, _)| *gap <= NEAREST_MAX_MS)
        .min_by_key(|(gap, _)| *gap)
        .map(|(_, s)| s)
}

/// Moment depuis le début de la session : « 03:12 », « 1:02:03 » au-delà
/// d'une heure.
pub fn timestamp(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Texte par intervenant : un paragraphe « [03:12] Intervenant N : … » par
/// prise de parole (moment où elle commence), numéros dans l'ordre
/// d'apparition. Un segment non attribué rejoint la prise de parole en cours.
pub fn label(segments: &[TimedText], turns: &[Turn]) -> String {
    let mut order: Vec<i32> = Vec::new(); // id du modèle -> rang d'apparition
    // (numéro affiché, début en ms, texte) ; numéro 0 = intervenant inconnu.
    let mut blocks: Vec<(usize, i64, String)> = Vec::new();
    for seg in segments {
        let text = seg.text.trim();
        if text.is_empty() {
            continue;
        }
        let num = speaker_of(seg, turns).map(|s| match order.iter().position(|&o| o == s) {
            Some(i) => i + 1,
            None => {
                order.push(s);
                order.len()
            }
        });
        match (num, blocks.last_mut()) {
            (Some(n), Some((last, _, buf))) if *last == n => {
                buf.push(' ');
                buf.push_str(text);
            }
            (None, Some((_, _, buf))) => {
                buf.push(' ');
                buf.push_str(text);
            }
            (Some(n), _) => blocks.push((n, seg.t0_ms, text.to_string())),
            (None, None) => blocks.push((0, seg.t0_ms, text.to_string())),
        }
    }
    blocks
        .iter()
        .map(|(n, t0, t)| {
            let at = timestamp(*t0);
            if *n == 0 {
                format!("[{at}] {t}")
            } else {
                format!("[{at}] Intervenant {n} : {t}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(t0: i64, t1: i64, text: &str) -> TimedText {
        TimedText { t0_ms: t0, t1_ms: t1, text: text.into() }
    }

    fn turn(t0: i64, t1: i64, speaker: i32) -> Turn {
        Turn { t0_ms: t0, t1_ms: t1, speaker }
    }

    #[test]
    fn segment_goes_to_majority_speaker() {
        // 1 s du locuteur 1, 3 s du locuteur 2 pendant le segment.
        let turns = [turn(0, 1_000, 1), turn(1_000, 4_000, 2)];
        assert_eq!(speaker_of(&seg(0, 4_000, "x"), &turns), Some(2));
    }

    #[test]
    fn segment_without_overlap_takes_nearest_turn() {
        let turns = [turn(0, 1_000, 1), turn(10_000, 12_000, 2)];
        assert_eq!(speaker_of(&seg(1_500, 2_000, "x"), &turns), Some(1));
        assert_eq!(speaker_of(&seg(5_000, 6_000, "x"), &turns), None, "trop loin des deux tours");
    }

    #[test]
    fn label_merges_turns_and_numbers_by_appearance() {
        // Le modèle numérote 3 puis 1 : affichés Intervenant 1 puis 2.
        let turns = [turn(0, 4_000, 3), turn(4_000, 8_000, 1), turn(8_000, 10_000, 3)];
        let segs = [
            seg(0, 2_000, "Bonjour."),
            seg(2_000, 4_000, "Ça va ?"),
            seg(4_000, 8_000, "Très bien."),
            seg(8_000, 10_000, "Parfait."),
        ];
        assert_eq!(
            label(&segs, &turns),
            "[00:00] Intervenant 1 : Bonjour. Ça va ?\n\n[00:04] Intervenant 2 : Très bien.\n\n[00:08] Intervenant 1 : Parfait."
        );
    }

    #[test]
    fn unattributed_segment_joins_current_turn() {
        let turns = [turn(0, 2_000, 1)];
        let segs = [seg(0, 2_000, "Un."), seg(20_000, 21_000, "Deux.")];
        assert_eq!(label(&segs, &turns), "[00:00] Intervenant 1 : Un. Deux.");
    }

    #[test]
    fn timestamp_format() {
        assert_eq!(timestamp(0), "00:00");
        assert_eq!(timestamp(59_999), "00:59");
        assert_eq!(timestamp(192_000), "03:12");
        assert_eq!(timestamp(3_723_000), "1:02:03");
        assert_eq!(timestamp(-5), "00:00");
    }

    #[test]
    fn unknown_speaker_block_keeps_its_time() {
        // Aucun tour de parole proche : bloc sans intervenant, mais horodaté.
        let segs = [seg(65_000, 66_000, "Musique.")];
        assert_eq!(label(&segs, &[]), "[01:05] Musique.");
    }

    /// Nemotron 3 réel (GGUF via FLASHSTT_TEST_DIARIZE) : notre version du
    /// moteur doit charger le modèle et produire des tours de parole.
    #[test]
    fn sortformer_runs_on_real_audio() {
        let Some(path) = std::env::var_os("FLASHSTT_TEST_DIARIZE").map(std::path::PathBuf::from) else {
            eprintln!("FLASHSTT_TEST_DIARIZE absent : skippé");
            return;
        };
        let pcm = crate::transcriber::test_support::load_wav_16k();
        let started = std::time::Instant::now();
        let turns = run(&path, &pcm, "auto").expect("diarisation");
        eprintln!("DIARISATION: {} tours en {:?} : {turns:?}", turns.len(), started.elapsed());
        assert!(!turns.is_empty(), "aucun tour de parole sur un enregistrement parlé");
        assert!(turns.iter().all(|t| (1..=8).contains(&t.speaker)));
    }

    #[test]
    fn legacy_model_is_removed_but_current_kept() {
        let dir = std::env::temp_dir().join(format!("fstt_diar_legacy_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LEGACY_FILES[0]), b"x").unwrap();
        std::fs::write(dir.join(FILE), b"x").unwrap();
        remove_legacy(&dir);
        assert!(!dir.join(LEGACY_FILES[0]).exists());
        assert!(dir.join(FILE).exists(), "le modèle courant ne doit pas être touché");
        remove_legacy(&dir); // sans ancien fichier : rien à faire, pas d'erreur
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn empty_segments_are_skipped() {
        let turns = [turn(0, 2_000, 1)];
        let segs = [seg(0, 1_000, "  "), seg(1_000, 2_000, "Oui.")];
        assert_eq!(label(&segs, &turns), "[00:01] Intervenant 1 : Oui.");
    }
}
