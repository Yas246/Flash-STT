//! La conversation : on l'ouvre une fois, puis on parle. Chaque phrase est une
//! demande, une réponse à ce qui est proposé, ou la fin.
//!
//! Un micro ouvert entend tout : ce qui n'est clairement rien de cela est
//! ignoré, et un « oui » ne compte que s'il répond à une question déjà posée.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::command::plain;

/// Sans rien entendre d'utile pendant ce temps, le micro se ferme.
pub const QUIET: Duration = Duration::from_secs(60);
/// Demandes gardées pendant qu'une autre se fait.
const MOST_WAITING: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Yes,
    No,
    /// Arrêter ce qui se fait, et continuer à écouter.
    Stop,
    /// Fermer la conversation.
    End,
    /// Refuser ce qui est proposé, et faire ceci.
    Instead(String),
    Ask(String),
    /// À faire quand ce qui est en cours sera fini : « ensuite, … ».
    Then(String),
    Nothing,
}

/// Jamais une syllabe : un « hum » ou un « Louis » s'entendent « oui », et un
/// accord envoie pour de bon. « C'est d'accord » est la phrase la mieux
/// entendue de celles essayées ; « je confirme » l'est mal.
const YES: [&str; 11] = [
    "c est d accord", "oui c est d accord", "ok c est d accord", "c est d accord envoie", "j accepte", "oui j accepte", "je confirme", "oui je confirme", "envoie le message", "oui envoie le message",
    "c est d accord merci",
];
/// Un accord trop court pour être sûr : on ne fait rien, la question reste.
const SHORT: [&str; 13] = ["oui", "ouais", "ok", "okay", "d accord", "vas y", "oui vas y", "envoie", "oui envoie", "c est bon", "valide", "yes", "oui oui"];
const NO: [&str; 13] = ["no no", "don t", "don t send it", "i refuse", "non", "non non", "non merci", "refuse", "je refuse", "surtout pas", "n envoie pas", "non n envoie pas", "no"];
const STOP: [&str; 14] = ["stop it", "wait", "cancel", "stop", "stop stop", "arrete", "arrete toi", "arrete tout", "attends", "annule", "annule tout", "non arrete", "non stop", "laisse tomber"];
/// Pas « merci » tout seul : Whisper l'écrit parfois sur du silence.
const END: [&str; 15] = [
    "that s all", "that s it", "that s all thank you", "stop listening", "i m done",
    "c est tout", "c est tout merci", "merci c est tout", "ce sera tout", "arrete d ecouter", "arrete de m ecouter", "termine", "j ai fini", "on a fini", "au revoir",
];

const THEN: [&str; 7] = ["et ensuite", "ensuite", "et apres", "apres ca", "et puis", "puis", "then"];

/// Ce que veut dire cette phrase. `asked` : une réponse est attendue, et vrai si
/// le micro s'est ouvert après la question. Un « oui » commencé avant répondait
/// à autre chose. `busy` : quelque chose est en train de se faire.
pub fn hear(text: &str, asked: Option<bool>, busy: bool) -> Said {
    let said = plain(text);
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    let is = |list: &[&str]| list.contains(&said.as_str());
    if is(&STOP) {
        return if busy { Said::Stop } else { Said::Nothing };
    }
    if let Some(after) = asked {
        if is(&NO) || (said.ends_with("pas d accord") && said.split(' ').count() <= 6) {
            return Said::No;
        }
        if is(&YES) {
            return if after { Said::Yes } else { Said::Nothing };
        }
    }
    if is(&END) {
        return Said::End;
    }
    // Un oui mal entendu (« oui, my break ») n'est pas une nouvelle demande.
    if is(&SHORT) || (asked.is_some() && said.starts_with("oui") && said.split(' ').count() <= 4) {
        return Said::Nothing;
    }
    // Un mot seul est un bruit, une toux ou un « voilà », pas une demande.
    if said.split(' ').count() < 2 || is(&YES) || is(&NO) {
        return Said::Nothing;
    }
    let text = text.trim().to_string();
    if asked.is_some() {
        return Said::Instead(text);
    }
    if !busy {
        return Said::Ask(text);
    }
    // Pendant qu'il travaille, on parle souvent pour soi. Tout mettre en file
    // faisait exécuter des phrases qui n'étaient pas des demandes.
    match THEN.iter().find(|w| said.starts_with(**w)) {
        Some(w) => {
            let mut left = w.split(' ').count();
            let rest = text.split_inclusive(|c: char| !c.is_alphanumeric()).skip_while(|p| {
                let word = p.chars().any(char::is_alphanumeric);
                let skip = left > 0 || !word;
                left -= usize::from(word && left > 0);
                skip
            });
            let rest: String = rest.collect();
            if rest.trim().is_empty() { Said::Nothing } else { Said::Then(rest.trim().to_string()) }
        }
        None => Said::Nothing,
    }
}

#[derive(Default)]
pub struct Talk {
    on: AtomicBool,
    /// Numéro de la conversation : le veilleur d'une ancienne ne ferme pas la
    /// nouvelle.
    turn: AtomicU64,
    heard_at: Mutex<Option<Instant>>,
    next: Mutex<VecDeque<String>>,
}

impl Talk {
    pub fn on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// Ouvre, et rend le numéro de cette conversation.
    pub fn open(&self) -> u64 {
        self.touch();
        self.clear();
        self.on.store(true, Ordering::Release);
        self.turn.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Faux si elle était déjà fermée.
    pub fn close(&self) -> bool {
        self.clear();
        self.on.swap(false, Ordering::AcqRel)
    }

    pub fn is(&self, turn: u64) -> bool {
        self.on() && self.turn.load(Ordering::Acquire) == turn
    }

    pub fn touch(&self) {
        *self.heard_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }

    pub fn quiet(&self) -> bool {
        self.heard_at.lock().unwrap_or_else(PoisonError::into_inner).is_none_or(|t| t.elapsed() >= QUIET)
    }

    pub fn later(&self, request: String) {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        if next.len() < MOST_WAITING {
            next.push_back(request);
        }
    }

    pub fn next(&self) -> Option<String> {
        self.next.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
    }

    pub fn clear(&self) {
        self.next.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATE: Option<bool> = Some(true);

    #[test]
    fn a_yes_only_answers_a_question() {
        assert_eq!(hear("C'est d'accord.", LATE, true), Said::Yes);
        assert_eq!(hear("Oui, je confirme !", LATE, true), Said::Yes);
        assert_eq!(hear("Je confirme.", None, true), Said::Nothing);
        // Ce que Whisper écrit pour « hum », « Louis » ou « oui, vas-y ».
        for unsure in ["Oui.", "Oui, my break.", "Vas-y !", "D'accord."] {
            assert_eq!(hear(unsure, LATE, true), Said::Nothing, "{unsure}");
        }
        for other in ["Ce n'est pas d'accord", "C'est pas d'accord", "Je ne confirme pas", "J'ai accepté"] {
            assert_ne!(hear(other, LATE, true), Said::Yes, "{other}");
        }
        assert_eq!(hear("Vas-y.", None, false), Said::Nothing);
        // Dit avant que la question ne soit à l'écran.
        assert_eq!(hear("Je confirme.", Some(false), true), Said::Nothing);
        // Une phrase qui contient oui n'est pas un accord.
        assert!(matches!(hear("Oui mais dis plutôt quinze minutes", LATE, true), Said::Instead(_)));
    }

    #[test]
    fn a_no_is_heard_at_once() {
        assert_eq!(hear("Non.", Some(false), true), Said::No);
        assert_eq!(hear("Non, dis plutôt demain", LATE, true), Said::Instead("Non, dis plutôt demain".into()));
        assert_eq!(hear("Non, c'est pas d'accord.", LATE, true), Said::No);
        assert_eq!(hear("Stop !", LATE, true), Said::Stop);
        assert_eq!(hear("Attends.", None, true), Said::Stop);
        assert_eq!(hear("Stop", None, false), Said::Nothing);
    }

    #[test]
    fn talking_over_its_work_is_not_an_order() {
        assert_eq!(hear("Mais qu'est-ce qu'il fait là", None, true), Said::Nothing);
        assert_eq!(hear("Ouvre Telegram", None, true), Said::Nothing);
        assert_eq!(hear("Ensuite, ouvre l'app Notes.", None, true), Said::Then("ouvre l'app Notes.".into()));
        assert_eq!(hear("Ensuite", None, true), Said::Nothing);
        assert_eq!(hear("Ouvre Telegram", None, false), Said::Ask("Ouvre Telegram".into()));
    }

    #[test]
    fn noise_is_not_a_request() {
        for noise in ["", " ", "Hum.", "Voilà.", "..."] {
            assert_eq!(hear(noise, None, false), Said::Nothing, "{noise}");
        }
        assert_eq!(hear("C'est tout, merci.", None, false), Said::End);
        assert_eq!(hear("Et à Maman aussi", None, false), Said::Ask("Et à Maman aussi".into()));
    }

    #[test]
    fn requests_wait_their_turn_and_leave_with_the_talk() {
        let t = Talk::default();
        let first = t.open();
        assert!(t.is(first) && !t.quiet());
        t.later("un".into());
        t.later("deux".into());
        assert_eq!(t.next().as_deref(), Some("un"));
        assert!(t.close() && !t.close());
        assert_eq!(t.next(), None);
        let second = t.open();
        assert!(!t.is(first) && t.is(second));
    }
}
