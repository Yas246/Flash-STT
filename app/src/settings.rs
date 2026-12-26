use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum InsertionMode { Direct, ClipboardPaste, ClipboardOnly }

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum RecordMode { Vad, Manual, PushToTalk }

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    /// Le raccourci principal : parler à son Mac, ou dicter sous Windows.
    pub hotkey: String,
    pub hotkey_pause: String,
    /// Raccourci du mode Session (démarrer / arrêter).
    pub hotkey_session: String,
    /// Dicter un texte (Mac).
    #[serde(alias = "hotkey_pilot")]
    pub hotkey_dictate: String,
    /// Qui réfléchit : "local" | "claude" | "codex" | "opencode".
    pub pilot_brain: String,
    /// Laisser un agent déjà ouvert piloter par `flash-stt mcp`.
    pub pilot_door: bool,
    /// Source du mode Session : "pc" (son du PC seul) ou "both" (PC + micro).
    pub session_source: String,
    /// Mode Session : identifier les intervenants à l'arrêt (Sortformer).
    pub session_diarize: bool,
    pub record_mode: RecordMode,
    pub insertion_mode: InsertionMode,
    pub restore_clipboard: bool,
    pub sounds_enabled: bool,
    pub sound_volume: u32,
    pub close_to_tray: bool,
    pub overlay_position: String,
    /// Position de la pastille « ● durée » du mode Session (mêmes valeurs).
    pub session_pill_position: String,
    /// Indicateur de niveau audio de l'overlay : "bar" (barre) | "wave" (ondes).
    pub meter_style: String,
    /// Lancé par Windows (démarrage auto) : rester dans la zone de
    /// notification sans ouvrir la fenêtre. Un lancement manuel l'ouvre.
    pub start_minimized: bool,
    /// Collecte de données (opt-in) : chaque dictée est conservée (audio
    /// 16 kHz + texte) pour le fine-tuning des modèles. Voir `collect.rs`.
    pub data_collection: bool,
    /// Identifiant anonyme du contributeur (aléatoire, créé à l'activation).
    pub collect_contributor: String,
    /// Apparence : "cahier" | "net" | "contraste" (voir `ui/theme.rs`).
    pub look: String,
    /// L'introduction a été faite ou passée.
    pub welcomed: bool,
    /// « Ouvre Spotify » ouvre l'app au lieu de l'écrire.
    pub voice_commands: bool,
    pub partial_preview: bool, // bottom-center | top-center | top-left | top-right | bottom-left | bottom-right
    pub accent: String,
    pub theme: String,
    pub engine_backend: String, // auto | cpu | cuda
    pub log_level: String,
    pub insert_delay_ms: u32,
    pub silence_duration_ms: u32,
    pub vad_threshold: f32,
    pub audio_device: String, // vide = périphérique par défaut
    pub language: String,
    pub model_name: String,
    /// Durée max d'un enregistrement (s) : au-delà, arrêt + transcription. 0 = aucune limite.
    pub max_recording_s: u32,
    pub auto_unload_minutes: u32, // 0 = jamais
}

/// Sur Mac, Ctrl + Espace est refusé (décision du 2026-12-26) : le système s'en
/// sert pour changer de clavier.
pub const HOTKEY: &str = if cfg!(target_os = "macos") { "shift+super+space" } else { "ctrl+space" };
const HOTKEY_SESSION: &str = if cfg!(target_os = "macos") { "ctrl+shift+s" } else { "ctrl+shift+space" };

// Valeurs livrées : la configuration d'usage du créateur de l'app (décision
// du 2026-12-24), sauf ce qui demande un téléchargement ou un accord
// (identification des intervenants, collecte de données).
impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: HOTKEY.into(),
            hotkey_pause: "ctrl+shift+p".into(),
            hotkey_session: HOTKEY_SESSION.into(),
            hotkey_dictate: "ctrl+shift+a".into(),
            pilot_brain: "local".into(),
            pilot_door: false,
            session_source: "pc".into(),
            session_diarize: false,
            record_mode: RecordMode::Manual,
            insertion_mode: InsertionMode::ClipboardPaste,
            restore_clipboard: false,
            sounds_enabled: true,
            sound_volume: 10,
            close_to_tray: true,
            overlay_position: "bottom-center".into(),
            session_pill_position: "bottom-center".into(),
            meter_style: "wave".into(),
            start_minimized: true,
            data_collection: false,
            collect_contributor: String::new(),
            look: "cahier".into(),
            welcomed: false,
            voice_commands: true,
            partial_preview: true,
            accent: "blue".into(),
            theme: "system".into(),
            engine_backend: "auto".into(),
            log_level: "off".into(),
            insert_delay_ms: 120,
            silence_duration_ms: 1500,
            vad_threshold: 0.015,
            audio_device: String::new(),
            language: "fr".into(),
            model_name: crate::models::SUGGESTED[0].into(),
            max_recording_s: 0,
            auto_unload_minutes: 5,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string()))
        {
            Ok(s) => s,
            Err(e) => {
                log::warn!("Settings load failed ({}), using defaults", e);
                Self::default()
            }
        }
    }

    pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(s).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_path(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("flashstt3_settings_{}.json", tag));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn defaults_are_sane() {
        let s = Settings::default();
        assert_eq!(s.hotkey, HOTKEY);
        assert_eq!(s.insertion_mode, InsertionMode::ClipboardPaste);
        assert!(!s.restore_clipboard);
        assert_eq!(s.record_mode, RecordMode::Manual);
        assert_eq!(s.silence_duration_ms, 1500);
        assert_eq!(s.max_recording_s, 0);
        // Ce qui demande un téléchargement ou un accord reste désactivé.
        assert!(!s.session_diarize);
        assert!(!s.data_collection);
        assert!(s.collect_contributor.is_empty());
    }

    #[test]
    fn roundtrip_preserves_custom_fields() {
        let s = Settings { hotkey: "ctrl+alt+f9".into(), ..Settings::default() };
        let p = tmp_path("rt");
        Settings::save(&p, &s).unwrap();
        let s2 = Settings::load(&p);
        assert_eq!(s2.hotkey, "ctrl+alt+f9");
        assert_eq!(s2.insertion_mode, InsertionMode::ClipboardPaste);
    }

    #[test]
    fn missing_file_yields_defaults() {
        let s = Settings::load(&tmp_path("missing"));
        assert_eq!(s.hotkey, HOTKEY);
    }

    #[test]
    fn corrupted_file_yields_defaults() {
        let p = tmp_path("bad");
        std::fs::write(&p, "{ not json").unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.hotkey, HOTKEY);
    }

    #[test]
    fn partial_json_keeps_defaults_for_missing_fields() {
        // serde(default) + rename_all(lowercase) : un JSON minimal doit se charger.
        let p = tmp_path("partial");
        std::fs::write(&p, r#"{"record_mode":"vad"}"#).unwrap();
        let s = Settings::load(&p);
        assert_eq!(s.record_mode, RecordMode::Vad);
        assert_eq!(s.hotkey, HOTKEY);
    }
}
