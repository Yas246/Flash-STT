//! Flash STT : dictée vocale locale. Interface Rune, moteur transcribe.cpp.

// Même avertissement que dans main.rs, pour l'exécutable de test.
#![cfg_attr(all(test, target_os = "macos"), allow(linker_messages))]

mod ahead;
mod audio;
mod clipboard;
mod collect;
mod command;
mod controller;
mod diarize;
mod engine;
mod history;
mod host;
mod logging;
mod models;
#[cfg(target_os = "macos")]
mod pilot;
mod platform;
mod postprocess;
mod session;
mod session_audio;
mod settings;
mod sounds;
mod state;
mod transcriber;
mod ui;
mod vad;

/// Identifiant de l'app et nom de son dossier de données. Ne pas changer :
/// les utilisateurs existants y ont leurs modèles et leur historique.
pub const APP_ID: &str = "com.flashstt.app";

pub fn run() {
    // Lancé par un agent, pas par la personne : aucune fenêtre.
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        return pilot::bridge::mcp(&controller::Paths::system().root);
    }
    // Les noyaux « tensor » de ggml sur M5 donnent un texte vide ou faux ;
    // ceux des Mac précédents sont justes, on garde ceux-là partout.
    #[cfg(target_os = "macos")]
    // SAFETY: aucun autre thread n'existe encore pour lire l'environnement.
    unsafe {
        std::env::set_var("GGML_METAL_TENSOR_DISABLE", "1");
    }
    host::run();
}
