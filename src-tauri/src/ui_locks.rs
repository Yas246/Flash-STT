//! Verrous de régression UI : assertions de structure sur les fichiers
//! frontend (pas de framework DOM test ici — on verrouille en lisant les
//! sources). Chaque régression déjà corrigée une fois doit rester fixée.

use std::path::Path;

fn read(rel: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    let disp = p.display().to_string();
    std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{} lisible : {e}", disp))
}

#[cfg(test)]
mod path_check {
    #[test]
    fn overlay_path_is_valid() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../src/lib/Overlay.svelte");
        assert!(p.exists(), "Overlay.svelte trouvé via {}", p.display());
    }
}

fn block(src: &str, start_marker: &str) -> String {
    let i = src.find(start_marker).unwrap_or_else(|| panic!("bloc {} présent", start_marker));
    src[i..].chars().take(260).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'accent choisi doit teinter tout le pop-up : dot d'enregistrement ET
    /// jauge de niveau audio. La jauge a déjà régressé une fois vers #e5484d
    /// en dur — verrouillée maintenant.
    #[test]
    fn overlay_accent_on_meter_and_dot() {
        let src = read("../src/lib/Overlay.svelte");
        let fill = block(&src, ".fill {");
        assert!(fill.contains("var(--accent)"), "jauge .fill = var(--accent)");
        assert!(!fill.contains('#'), "aucune couleur hex en dur dans .fill");

        let dot = block(&src, ".dot.recording {");
        assert!(dot.contains("var(--accent)"), "dot recording = var(--accent)");
    }

    /// La prévisualisation ne doit jamais montrer de scrollbar (retour user).
    #[test]
    fn overlay_partial_has_no_scrollbar() {
        let src = read("../src/lib/Overlay.svelte");
        let partial = block(&src, ".partial {");
        assert!(
            partial.contains("scrollbar-width: none"),
            "preview sans scrollbar"
        );
    }

    /// Les 5 accents existent dans la palette (blue/purple/green/orange/pink)
    /// et l'overlay lit bien get_settings pour les appliquer.
    #[test]
    fn overlay_reads_accent_from_settings() {
        let src = read("../src/lib/Overlay.svelte");
        for a in ["blue", "purple", "green", "orange", "pink"] {
            assert!(src.contains(&format!("{}:", a)), "accent {} défini", a);
        }
        assert!(src.contains("get_settings"), "l'overlay charge get_settings");
    }

    /// Décision du 2026-12-24 : l'aperçu est activé par défaut (configuration
    /// livrée) ; le moteur ONNX n'est plus proposé au catalogue.
    #[test]
    fn preview_on_by_default_and_onnx_hidden() {
        let s = crate::settings::Settings::default();
        assert!(s.partial_preview, "aperçu activé par défaut (configuration livrée)");
        let catalog = crate::models::catalog();
        assert!(
            !catalog.iter().any(|m| m.kind == "streaming"),
            "aucun modèle ONNX/streaming proposé au catalogue"
        );
        assert!(catalog.iter().any(|m| m.id.contains("nemotron")), "le GGUF Nemotron reste proposé");
    }

    /// La prévisualisation est un INSTANTANÉ : l'overlay remplace le texte
    /// affiché. Il le concaténait — le stream natif aurait montré
    /// « Bonjour Bonjour comment Bonjour comment… ».
    #[test]
    fn overlay_replaces_preview_text() {
        let src = read("../src/lib/Overlay.svelte");
        assert!(!src.contains("partial-text"), "l'ancien événement, concaténé, n'existe plus");
        let handler = block(&src, "listen<string>(\"preview-text\"");
        assert!(handler.contains("partial = e.payload"), "l'overlay affiche l'instantané reçu");
        assert!(!handler.contains("partial + "), "l'overlay ne doit pas concaténer");
    }
}
