// Pas de console en plus de la fenêtre sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// En debug sur Mac, l'éditeur de liens prévient que la table d'exceptions
// dépasse 16 Mo (Rune et onnxruntime non optimisés). Sans effet sur l'app.
#![cfg_attr(all(debug_assertions, target_os = "macos"), allow(linker_messages))]

fn main() {
    flash_stt::run();
}
