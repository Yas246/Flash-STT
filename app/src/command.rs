//! « Ouvre Spotify », « clique sur Nouveau message » : une dictée qui n'est
//! faite que d'ordres agit au lieu d'écrire. Aucun modèle n'interprète
//! l'ordre : des tournures connues, sinon c'est du texte.

use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Nom affiché.
    pub name: String,
    /// Ce que le système ouvre (chemin, identifiant).
    pub target: String,
    /// Noms sous lesquels on peut l'appeler, normalisés.
    called: Vec<String>,
    /// Nom dans la langue de la personne, s'il est différent.
    local: Option<String>,
}

impl App {
    pub fn new(name: &str, others: &[&str], target: &str) -> Self {
        let mut called: Vec<String> = std::iter::once(name).chain(others.iter().copied()).map(plain).filter(|n| !n.is_empty()).collect();
        // « VS Code » pour Visual Studio Code : les initiales, sauf du dernier mot.
        let long: Vec<String> = called.iter().filter_map(|n| initials(n)).collect();
        called.extend(long);
        let local = others.iter().find(|o| !o.is_empty()).map(|o| (*o).to_string());
        Self { name: name.to_string(), target: target.to_string(), called, local }
    }

    /// Le nom sous lequel la personne la connaît : Calculatrice, pas Calculator.
    pub fn shown(&self) -> &str {
        self.local.as_deref().unwrap_or(&self.name)
    }
}

const VERBS: [&str; 12] =
    ["ouvre", "ouvres", "ouvrir", "ouvrez", "lance", "lances", "lancer", "lancez", "demarre", "demarrer", "open", "launch"];
/// Politesses, avant ou après, qui ne changent pas l'ordre.
const BEFORE: [&str; 17] = ["can", "could", "you", "just", "bon", "va", "et", "tu", "peux", "pourrais", "est", "ce", "que", "ok", "alors", "please", "vas"];
const AFTER: [&str; 13] = ["thanks", "now", "for", "me", "s", "il", "te", "vous", "plait", "stp", "please", "merci", "maintenant"];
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

// ---- Agir dans l'app devant ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Enter, Escape, Tab, Space, Delete, Left, Right, Up, Down, PageUp, PageDown, Top, Bottom }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut { Copy, Paste, Undo, Redo, Save, SelectAll, Find, Reload, NewTab, CloseTab, NextTab, PreviousTab, NewWindow, CloseWindow, Minimize }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Open(App),
    Quit(App),
    Click(String),
    Write(String),
    Press(Key),
    Shortcut(Shortcut),
    /// Zéro coupe le son.
    Volume(i32),
    /// Adresse complète, et ce qu'on cherche.
    Search(String, String),
}

impl Order {
    /// Ce que la bande affiche une fois l'ordre exécuté.
    pub fn told(&self) -> (String, &'static str) {
        match self {
            Self::Open(a) => (a.name.clone(), "s'ouvre"),
            Self::Quit(a) => (a.name.clone(), "se ferme"),
            Self::Click(what) => (what.clone(), "cliqué"),
            Self::Write(what) => (what.clone(), "écrit"),
            Self::Press(_) | Self::Shortcut(_) => ("C'est fait".into(), ""),
            Self::Volume(0) => ("Son".into(), "coupé"),
            Self::Volume(n) => ("Son".into(), if *n > 0 { "plus fort" } else { "moins fort" }),
            Self::Search(_, what) => (what.clone(), "recherché"),
        }
    }

    /// Ces ordres passent par l'accord Accessibilité.
    pub fn needs_access(&self) -> bool {
        matches!(self, Self::Click(_) | Self::Write(_) | Self::Press(_) | Self::Shortcut(_))
    }

    /// Finit par des mots libres : seule la personne sait quand c'est fini.
    pub fn open_ended(&self) -> bool {
        matches!(self, Self::Write(_) | Self::Search(..))
    }
}

/// Les phrases entières, déjà normalisées.
fn fixed(said: &str) -> Option<Order> {
    use Order::{Press, Shortcut as Do, Volume};
    use Shortcut::*;
    Some(match said {
        "copie" | "copie ca" | "copie la selection" => Do(Copy),
        "colle" | "colle ca" | "colle le ici" => Do(Paste),
        "annule ca" | "annule la derniere action" => Do(Undo),
        "retablis" | "retablis ca" => Do(Redo),
        "enregistre le document" | "enregistre le fichier" | "sauvegarde le document" | "sauvegarde le fichier" => Do(Save),
        "selectionne tout" | "tout selectionner" => Do(SelectAll),
        "cherche dans la page" | "recherche dans la page" => Do(Find),
        "recharge la page" | "actualise la page" | "rafraichis la page" => Do(Reload),
        "nouvel onglet" | "ouvre un nouvel onglet" | "ouvre un onglet" => Do(NewTab),
        "ferme l onglet" | "ferme cet onglet" => Do(CloseTab),
        "onglet suivant" | "va a l onglet suivant" => Do(NextTab),
        "onglet precedent" | "va a l onglet precedent" => Do(PreviousTab),
        "nouvelle fenetre" | "ouvre une nouvelle fenetre" => Do(NewWindow),
        "ferme la fenetre" | "ferme cette fenetre" => Do(CloseWindow),
        "reduis la fenetre" | "minimise la fenetre" => Do(Minimize),
        "descends" | "descends la page" | "fais defiler" | "fais defiler vers le bas" | "page suivante" => Press(Key::PageDown),
        "monte la page" | "remonte" | "remonte la page" | "fais defiler vers le haut" => Press(Key::PageUp),
        "va tout en haut" | "remonte tout en haut" | "va en haut de la page" => Press(Key::Top),
        "va tout en bas" | "descends tout en bas" | "va en bas de la page" => Press(Key::Bottom),
        "monte le son" | "monte le volume" | "augmente le son" | "augmente le volume" | "plus fort" => Volume(12),
        "baisse le son" | "baisse le volume" | "diminue le son" | "diminue le volume" | "moins fort" => Volume(-12),
        "coupe le son" | "coupe le volume" => Volume(0),
        _ => return None,
    })
}

fn key(name: &str) -> Option<Key> {
    let name = name.strip_prefix("la touche ").or_else(|| name.strip_prefix("touche ")).unwrap_or(name);
    Some(match name {
        "entree" | "enter" | "retour" => Key::Enter,
        "echap" | "echappe" | "escape" => Key::Escape,
        "tab" | "tabulation" => Key::Tab,
        "espace" | "la barre d espace" => Key::Space,
        "retour arriere" | "effacer" => Key::Delete,
        "fleche gauche" | "la fleche gauche" => Key::Left,
        "fleche droite" | "la fleche droite" => Key::Right,
        "fleche haut" | "fleche du haut" | "la fleche du haut" => Key::Up,
        "fleche bas" | "fleche du bas" | "la fleche du bas" => Key::Down,
        _ => return None,
    })
}

/// Enlève `n` mots normalisés du début, en gardant accents et majuscules du
/// reste. « clique-moi » compte pour deux mots.
fn after(text: &str, n: usize) -> &str {
    let mut left = n;
    let mut inside = false;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            if !inside && left == 0 {
                return &text[i..];
            }
            inside = true;
        } else if inside {
            inside = false;
            left = left.saturating_sub(1);
        }
    }
    ""
}

fn trimmed(text: &str) -> String {
    text.trim_matches(|c: char| c.is_whitespace() || ".,;:!?«»\"".contains(c)).to_string()
}

fn one(text: &str, apps: &[App]) -> Option<Order> {
    let said = plain(text);
    if let Some(o) = fixed(&said) {
        return Some(o);
    }
    let w: Vec<&str> = said.split(' ').collect();
    match w[..] {
        ["clique" | "cliques" | "cliquer" | "cliquez" | "click" | "appuie" | "appuyer" | "appuyez", "sur" | "on", ..] if w.len() > 2 && w.len() <= 10 => {
            if let Some(k) = key(&w[2..].join(" ")) {
                return Some(Order::Press(k));
            }
            // « le bouton Envoyer », « l'onglet Photos » : seul le nom compte.
            let mut n = 2;
            while n + 1 < w.len() && (ARTICLES.contains(&w[n]) || ["bouton", "lien", "onglet", "menu", "champ", "icone"].contains(&w[n])) {
                n += 1;
            }
            Some(Order::Click(trimmed(after(text, n))))
        }
        ["quitte" | "ferme" | "quitter" | "fermer", ref name @ ..] if !name.is_empty() => {
            find(&format!("ouvre {}", name.join(" ")), apps).cloned().map(Order::Quit)
        }
        ["cherche" | "recherche" | "chercher", "sur", site, _, ..] => search(site, &trimmed(after(text, 3))),
        ["cherche" | "recherche" | "chercher", .., "sur", site] if w.len() > 3 => {
            // Le dernier « sur » du texte d'origine, comme dans la version normalisée.
            let what = after(text, 1);
            let end = what.to_lowercase().rfind(" sur ")?;
            search(site, &trimmed(what.get(..end)?))
        }
        _ => find(text, apps).cloned().map(Order::Open),
    }
}

fn search(site: &str, what: &str) -> Option<Order> {
    let base = match site {
        "google" | "internet" => "https://www.google.com/search?q=",
        "youtube" => "https://www.youtube.com/results?search_query=",
        "wikipedia" => "https://fr.wikipedia.org/w/index.php?search=",
        _ => return None,
    };
    if what.is_empty() {
        return None;
    }
    let mut url = base.to_string();
    for b in what.bytes() {
        if b.is_ascii_alphanumeric() {
            url.push(char::from(b));
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    Some(Order::Search(url, what.to_string()))
}

/// Les ordres de ce texte, dans l'ordre où les faire. `None` : ce n'est pas
/// fait que d'ordres, donc c'est du texte.
pub fn orders(text: &str, apps: &[App]) -> Option<Vec<Order>> {
    if !cfg!(target_os = "macos") {
        return find(text, apps).cloned().map(|a| vec![Order::Open(a)]);
    }
    chain(text, apps, true)
}

const LINKS: [&str; 7] = [", et puis ", " et puis ", ", puis ", ", et ", " puis ", " et ", ", "];

fn chain(text: &str, apps: &[App], first: bool) -> Option<Vec<Order>> {
    if text.chars().count() > 400 {
        return None;
    }
    // « écris … » ne compte qu'après un autre ordre : seul, « écris-moi demain »
    // est une phrase à écrire.
    let written = (!first && matches!(plain(text).split(' ').next(), Some("ecris" | "tape"))).then(|| after(text, 1));
    if written.is_none() {
        if let Some(o) = one(text, apps) {
            return Some(vec![o]);
        }
    }
    let mut cuts: Vec<(usize, usize)> = LINKS.iter().flat_map(|l| text.match_indices(l).map(|(i, l)| (i, i + l.len()))).collect();
    cuts.sort_unstable_by_key(|&(i, end)| (i, std::cmp::Reverse(end)));
    for (i, end) in cuts {
        let Some(rest) = chain(&text[end..], apps, false) else { continue };
        let head = match written {
            // Dans des mots libres, seul un clic ou une touche marque la suite.
            Some(words) if matches!(rest[0], Order::Press(_) | Order::Click(_)) => {
                let skipped = text.len() - words.len();
                text.get(skipped..i).map(trimmed).filter(|w| !w.is_empty()).map(Order::Write)
            }
            Some(_) => None,
            None => one(&text[..i], apps),
        };
        if let Some(head) = head {
            return Some(std::iter::once(head).chain(rest).collect());
        }
    }
    written.map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).map(|w| vec![Order::Write(w)])
}

/// Écart entre le nom dit et un nom lu à l'écran ; zéro pour le même nom.
pub fn closeness(said: &str, label: &str) -> Option<u32> {
    let (said, label) = (plain(said), plain(label));
    if said.is_empty() || label.is_empty() {
        return None;
    }
    let (a, b) = (said.replace(' ', ""), label.replace(' ', ""));
    if a == b {
        return Some(0);
    }
    let words: Vec<&str> = label.split(' ').collect();
    let extra = words.len().saturating_sub(said.split(' ').count()) as u32;
    if a.len() >= 3 && extra <= 8 && format!(" {label} ").contains(&format!(" {said} ")) {
        return Some(10 + extra);
    }
    let slack = if a.len() >= 8 { 2 } else { 1 };
    let far = distance(&a, &b);
    (a.len() >= 5 && far <= slack).then_some(30 + far as u32)
}

/// Un clic qui ne se rattrape pas : il faut avoir dit le nom exact.
pub fn risky(label: &str) -> bool {
    const WORDS: [&str; 34] = [
        "envoyer", "envoi", "send", "supprimer", "delete", "effacer", "remove", "vider", "payer", "pay", "acheter", "buy", "commander", "publier", "publish", "post", "transferer", "virement",
        "confirmer", "confirm", "valider", "submit", "soumettre", "partager", "share", "appeler", "call", "installer", "install", "desinstaller", "uninstall", "deconnecter", "corbeille", "trash",
    ];
    plain(label).split(' ').any(|w| WORDS.contains(&w))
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
            ("Can you please open telegram?", "Telegram"),
            ("Could you open Telegram for me, please?", "Telegram"),
            ("Et ouvre Telegram", "Telegram"),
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

    #[cfg(target_os = "macos")]
    fn told(text: &str) -> String {
        orders(text, &apps()).map_or_else(
            || "texte".into(),
            |all| {
                let each = all.iter().map(|o| match o {
                    Order::Open(a) => format!("ouvre {}", a.name),
                    Order::Quit(a) => format!("quitte {}", a.name),
                    Order::Click(x) => format!("clic {x}"),
                    Order::Write(x) => format!("écrit {x}"),
                    Order::Search(url, _) => url.clone(),
                    o => format!("{o:?}"),
                });
                each.collect::<Vec<_>>().join(" | ")
            },
        )
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn orders_act_in_the_app_in_front() {
        for (said, does) in [
            ("Clique sur Nouveau message.", "clic Nouveau message"),
            ("Clique sur le bouton Réglages", "clic Réglages"),
            ("Appuie sur Entrée.", "Press(Enter)"),
            ("Appuie sur Suivant.", "clic Suivant"),
            ("Descends.", "Press(PageDown)"),
            ("Ferme l'onglet.", "Shortcut(CloseTab)"),
            ("Ouvre un nouvel onglet", "Shortcut(NewTab)"),
            ("Monte le son", "Volume(12)"),
            ("Quitte Spotify.", "quitte Spotify"),
            ("Cherche recette de crêpes sur YouTube.", "https://www.youtube.com/results?search_query=recette%20de%20cr%C3%AApes"),
            ("Cherche sur Google météo Cotonou", "https://www.google.com/search?q=m%C3%A9t%C3%A9o%20Cotonou"),
            ("Ouvre Notes et écris Bonjour à tous, ça va ?", "ouvre Notes | écrit Bonjour à tous, ça va ?"),
            ("Ouvre Notes, clique sur Nouvelle note, puis écris du pain et du lait.", "ouvre Notes | clic Nouvelle note | écrit du pain et du lait."),
            ("Ouvre Telegram, écris j'arrive et appuie sur Entrée.", "ouvre Telegram | écrit j'arrive | Press(Enter)"),
            ("Ouvre Google Chrome et ouvre un nouvel onglet", "ouvre Google Chrome | Shortcut(NewTab)"),
        ] {
            assert_eq!(told(said), does, "{said}");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn sentences_with_order_words_stay_text() {
        for said in [
            "Écris-moi quand tu arrives.",
            "Écris bonjour",
            "Cherche les clés dans le sac.",
            "Ferme la porte et ouvre la fenêtre",
            "Descends les poubelles",
            "Annule",
            "Copie le dossier sur la clé",
            "Il faut que tu cliques sur le lien",
            "Ouvre Spotify et mets la liste du matin",
            "Monte me voir et apporte du pain",
        ] {
            assert_eq!(told(said), "texte", "{said}");
        }
    }

    #[test]
    fn names_on_screen_are_matched_from_near_to_far() {
        assert_eq!(closeness("nouveau message", "Nouveau message"), Some(0));
        assert!(closeness("message", "Nouveau message") < closeness("reglage", "Réglages"));
        assert_eq!(closeness("ok", "Look"), None);
        assert_eq!(closeness("envoyer", "Annuler"), None);
        assert!(risky("Supprimer la note") && !risky("Nouvelle note"));
    }
}
