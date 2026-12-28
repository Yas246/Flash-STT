//! Nettoyage du texte transcrit : retire les hallucinations classiques de
//! Whisper sur le silence/bruit (« Amara.org », « [Musique] », sous-titres…).

const HALLUCINATIONS: &[&str] = &[
    "amara.org",
    "sous-titres",
    "sous-titrage",
    "sous-titre st",
    // Whisper, sur le silence ou la musique, crédite souvent Radio-Canada.
    "société radio-canada",
    "sous-titrage de radio-canada",
    "sous-titrage sociétaire",
    "sous-titres de radio-canada",
    "sous-titré par radio-canada",
    "subtitles by",
    "subtitle by",
    "[musique]",
    "(musique)",
    "musique de fin",
    " musique ",
    "[applaudissements]",
    "[rires]",
    "bruit de porte",
    "bruit de choc",
    "merci d'avoir regardé",
    "merci d'avoir regardé !",
    "thanks for watching",
    "please subscribe",
    "s'abonner",
];

/// Nettoie une transcription : supprime les segments d'hallucination, les
/// crochets/parenthèses de descriptions sonores, et les espaces multiples.
pub fn clean(text: &str) -> String {
    let mut out = text.to_string();
    for h in HALLUCINATIONS {
        out = out.to_lowercase().contains(h)
            .then(|| {
                // suppression insensible à la casse
                let low = out.to_lowercase();
                let mut res = String::new();
                let mut rest = out.as_str();
                let mut low_rest = low.as_str();
                while let Some(pos) = low_rest.find(h) {
                    res.push_str(&rest[..pos]);
                    rest = &rest[pos + h.len()..];
                    low_rest = &low_rest[pos + h.len()..];
                }
                res.push_str(rest);
                res
            })
            .unwrap_or(out);
    }
    // Descriptions sonores entre crochets/parenthèses : [Musique], (bruit)…
    let mut cleaned = String::new();
    let mut depth = 0i32;
    let mut last_keep = 0usize;
    for (i, c) in out.char_indices() {
        match c {
            '[' | '(' => {
                if depth == 0 {
                    cleaned.push_str(&out[last_keep..i]);
                }
                depth += 1;
            }
            ']' | ')' => {
                depth -= 1;
                if depth <= 0 {
                    depth = 0;
                    last_keep = i + c.len_utf8();
                }
            }
            _ => {}
        }
    }
    cleaned.push_str(&out[last_keep..]);
    // Espaces et ponctuation orpheline
    let mut final_text = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    final_text = final_text.trim_start_matches(|c: char| ",.-".contains(c)).trim().to_string();
    final_text
}

/// Nettoyage adapté aux PARTIELS de prévisualisation : en plus de `clean`,
/// casse les répétitions d'hallucination (« on du on du on du test on du »,
/// « oui oui oui oui »), un mot ou bigramme/trigramme répété 3× de suite est
/// compressé à une occurrence. Le texte final n'utilise PAS ce filtre (une
/// vraie répétition parlée peut être légitime).
pub fn clean_partial(text: &str) -> String {
    let cleaned = clean(text);
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0usize;
    while i < words.len() {
        let mut pushed = false;
        for n in (1..=3).rev() {
            if i + 3 * n <= words.len() && words[i..i + n] == words[i + n..i + 2 * n]
                && words[i..i + n] == words[i + 2 * n..i + 3 * n]
            {
                // 3 occurrences identiques consécutives -> en garder une
                let mut j = i + n;
                while j + n <= words.len() && words[j..j + n] == words[i..i + n] {
                    j += n;
                }
                out.extend_from_slice(&words[i..i + n]);
                i = j;
                pushed = true;
                break;
            }
        }
        if !pushed {
            out.push(words[i]);
            i += 1;
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_repeated_ngrams_in_partials() {
        assert_eq!(clean_partial("on du on du on du test on du"), "on du test on du");
        assert_eq!(clean_partial("oui oui oui oui"), "oui");
        assert_eq!(clean_partial("bonjour je dis bonjour je dis bonjour je dis"), "bonjour je dis");
        // une répétition simple (×2) reste légitime
        assert_eq!(clean_partial("je veux je veux du café"), "je veux je veux du café");
        // le clean classique passe aussi
        assert_eq!(clean_partial("Salut [Musique] le monde"), "Salut le monde");
    }
}
