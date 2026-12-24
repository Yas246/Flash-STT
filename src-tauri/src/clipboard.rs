//! Presse-papier via arboard — copie, lecture, restauration.

pub fn copy(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text.to_string()))
        .map_err(|e| format!("Presse-papier: {e}"))
}

pub fn get() -> Result<String, String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .map_err(|e| format!("Presse-papier: {e}"))
}

/// Sauvegarde le contenu actuel (pour restauration après collage auto).
pub fn save() -> Option<String> {
    get().ok()
}

/// Restaure un contenu sauvegardé. Silencieux en cas d'échec — le collage
/// a déjà réussi, on ne veut pas d'erreur parasite.
pub fn restore(prev: Option<String>) {
    if let Some(text) = prev {
        let _ = copy(&text);
    }
}
