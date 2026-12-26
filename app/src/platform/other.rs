//! Systèmes sans frappe simulée : le texte reste dans le presse-papier.

pub fn can_type() -> bool {
    false
}
pub fn open_typing_settings() {}
pub fn ask_to_type() {}
pub fn open_mic_settings() {}
pub fn keystrokes(units: &[u16]) -> Vec<Vec<u16>> {
    super::whole_chars(units)
}
pub fn type_units(_: &[u16]) -> Result<(), String> {
    Err("Frappe simulée indisponible sur ce système".into())
}
pub fn paste_clipboard() -> Result<(), String> {
    Err("Collage automatique indisponible sur ce système".into())
}
pub fn list_apps() -> Vec<crate::command::App> {
    Vec::new()
}
pub fn open_app(_: &str) -> Result<(), String> {
    Err("Ouverture d'app indisponible sur ce système".into())
}

pub fn in_front() -> bool {
    true
}
