//! « Ouvre Spotify » : une dictée qui n'est que cela ouvre l'app au lieu
//! d'écrire. Aucun modèle n'interprète l'ordre : un verbe, puis le nom d'une
//! app installée, sinon c'est du texte.

use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Nom affiché.
    pub name: String,
    /// Ce que le système ouvre (chemin, identifiant).
    pub target: String,
    /// Noms sous lesquels on peut l'appeler, normalisés.
    called: Vec<String>,
}

impl App {
    pub fn new(name: &str, others: &[&str], target: &str) -> Self {
        let mut called: Vec<String> = std::iter::once(name).chain(others.iter().copied()).map(plain).filter(|n| !n.is_empty()).collect();
        // « VS Code » pour Visual Studio Code : les initiales, sauf du dernier mot.
        let long: Vec<String> = called.iter().filter_map(|n| initials(n)).collect();
        called.extend(long);
        Self { name: name.to_string(), target: target.to_string(), called }
    }
}

const VERBS: [&str; 12] =
    ["ouvre", "ouvres", "ouvrir", "ouvrez", "lance", "lances", "lancer", "lancez", "demarre", "demarrer", "open", "launch"];
/// Politesses, avant ou après, qui ne changent pas l'ordre.
const BEFORE: [&str; 10] = ["tu", "peux", "pourrais", "est", "ce", "que", "ok", "alors", "please", "vas"];
const AFTER: [&str; 9] = ["s", "il", "te", "vous", "plait", "stp", "please", "merci", "maintenant"];
const ARTICLES: [&str; 8] = ["l", "le", "la", "les", "mon", "ma", "mes", "the"];

/// Minuscules, sans accents ni ponctuation, mots séparés d'une espace.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'î' | 'ï' | 'í' => out.push('i'),
            'ô' | 'ö' | 'ó' | 'õ' => out.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => out.push('u'),
            'ç' => out.push('c'),
            'œ' => out.push_str("oe"),
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn initials(name: &str) -> Option<String> {
    let words: Vec<&str> = name.split(' ').collect();
    let (last, first) = words.split_last()?;
    (first.len() >= 2).then(|| format!("{} {last}", first.iter().filter_map(|w| w.chars().next()).collect::<String>()))
}

/// Le nom demandé, et s'il était précédé d'un article (« ouvre la… »).
fn asked(text: &str) -> Option<(String, bool)> {
    let said = plain(text);
    let mut words: Vec<&str> = said.split(' ').collect();
    if words.len() > 12 {
        return None;
    }
    let verb = words.iter().position(|w| !BEFORE.contains(w))?;
    if !VERBS.contains(&words[verb]) {
        return None;
    }
    words.drain(..=verb);
    if matches!(words.first(), Some(&"moi" | &"nous")) {
        words.remove(0);
    }
    while words.len() > 1 && words.last().is_some_and(|w| AFTER.contains(w)) {
        words.pop();
    }
    let mut article = false;
    while words.len() > 1 && (ARTICLES.contains(&words[0]) || words[0] == "application" || words[0] == "app") {
        // « l'application Notes » nomme une app aussi sûrement que « Notes ».
        article = ARTICLES.contains(&words[0]);
        words.remove(0);
    }
    (!words.is_empty()).then(|| (words.join(" "), article))
}

/// L'app que ce texte demande d'ouvrir, si toute la dictée n'est que cela.
pub fn find<'a>(text: &str, apps: &'a [App]) -> Option<&'a App> {
    let (name, article) = asked(text)?;
    let tight = name.replace(' ', "");
    let exact = apps.iter().find(|a| a.called.iter().any(|c| *c == name || c.replace(' ', "") == tight));
    // « Ouvre la photo » est une phrase : derrière un article, le nom exact ou rien.
    if exact.is_some() || article || tight.len() < 4 {
        return exact;
    }
    // « Chrome » pour Google Chrome. Le nom le plus court gagne.
    let wanted: HashSet<&str> = name.split(' ').collect();
    let part = apps
        .iter()
        .filter(|a| a.called.iter().any(|c| wanted.is_subset(&c.split(' ').collect())))
        .min_by_key(|a| a.name.len());
    // Un nom propre mal entendu d'une ou deux lettres.
    part.or_else(|| {
        let slack = if tight.len() >= 8 { 2 } else { 1 };
        let near = |a: &App| a.called.iter().map(|c| distance(&c.replace(' ', ""), &tight)).min().unwrap_or(usize::MAX);
        (tight.len() >= 5).then(|| apps.iter().map(|a| (near(a), a)).filter(|(d, _)| *d <= slack).min_by_key(|(d, _)| *d))?.map(|(_, a)| a)
    })
}

/// Lettres à changer pour passer d'un mot à l'autre.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let swap = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = swap.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<App> {
        [("Spotify", ""), ("Google Chrome", ""), ("Google Docs", ""), ("Visual Studio Code", ""), ("Calculator", "Calculatrice"), ("Photos", ""), ("Notes", ""), ("Xcode", ""), ("Telegram", ""), ("TV", "")]
            .map(|(n, o)| App::new(n, &[o], n))
            .to_vec()
    }
    fn opens(text: &str) -> Option<String> {
        find(text, &apps()).map(|a| a.name.clone())
    }

    #[test]
    fn orders_open_the_right_app() {
        for (said, app) in [
            ("Ouvre Spotify.", "Spotify"),
            ("ouvre-moi Spotify, s'il te plaît", "Spotify"),
            ("Est-ce que tu peux lancer Chrome ?", "Google Chrome"),
            ("Ouvre la calculatrice.", "Calculator"),
            ("Lance VS Code", "Visual Studio Code"),
            ("Ouvre l'application Notes", "Notes"),
            ("Open Google Docs", "Google Docs"),
            ("Ouvre Télégramme.", "Telegram"),
            ("Ouvre Spotifi", "Spotify"),
            ("Ouvre X Code", "Xcode"),
        ] {
            assert_eq!(opens(said).as_deref(), Some(app), "{said}");
        }
    }

    #[test]
    fn sentences_stay_text() {
        for said in [
            "Ouvre la porte.",
            "Ouvre la photo",
            "Ouvre les yeux",
            "Ouvre",
            "",
            "Spotify",
            "Il ouvre Spotify tous les matins",
            "Ouvre Spotify et mets la liste du matin",
            "Ouvre le fichier que je t'ai envoyé",
            "Lance le débat",
            "Ouvre un compte",
        ] {
            assert_eq!(opens(said), None, "{said}");
        }
    }
}
