//! L'avance : transcrire pendant les pauses, pour que le texte soit déjà prêt
//! quand on arrête.
//!
//! Un modèle batch paie presque le même prix pour 3 ou 20 secondes d'audio.
//! Attendre la fin pour commencer, c'est donc faire attendre pour rien : à
//! chaque pause, tout ce qui a été dit est transcrit. Si rien n'a été dit
//! depuis, l'arrêt n'a plus rien à calculer.

use std::thread::JoinHandle;

const RATE: usize = 16_000;
/// Un silence de cette durée lance une transcription.
pub const PAUSE: usize = RATE / 5;
/// Trame de mesure du niveau : 30 ms.
const FRAME: usize = RATE * 30 / 1000;
/// Au-delà, une phrase finie est acquise et n'est plus relue.
const SETTLE: usize = 12 * RATE;
/// Au-delà, on fige même au milieu d'une phrase : Whisper lit par 30 s.
const FORCE: usize = 24 * RATE;

#[derive(Default)]
pub struct Ahead {
    /// Texte acquis, et l'échantillon où il s'arrête.
    done: String,
    done_upto: usize,
    /// Texte de `done_upto` jusqu'à cet échantillon, relu à chaque pause.
    ready: Option<(usize, String)>,
    /// Transcription en cours, et l'échantillon où elle s'arrête.
    running: Option<(usize, JoinHandle<()>)>,
    /// Le dernier aperçu montré.
    shown: String,
    /// La dictée est finie : plus rien ne doit partir.
    closed: bool,
}

/// Aucune trame de `audio` n'atteint `limit`.
pub fn quiet(audio: &[f32], limit: f32) -> bool {
    audio.chunks(FRAME).all(|f| f.iter().map(|s| s * s).sum::<f32>() / (f.len() as f32) < limit * limit)
}

/// La voix sans le silence autour, une demi-seconde de marge comprise. Après
/// quelques secondes de silence, Whisper répond « ... » au lieu des mots.
pub fn voiced(audio: &[f32], limit: f32) -> &[f32] {
    let loud = |f: &[f32]| !quiet(f, limit);
    let Some(first) = audio.chunks(FRAME).position(loud) else { return audio };
    let last = audio.chunks(FRAME).rposition(loud).unwrap_or(first);
    let start = (first * FRAME).saturating_sub(RATE / 2);
    &audio[start..((last + 1) * FRAME + RATE / 2).min(audio.len())]
}

/// Le niveau sous lequel on parle de silence. Plus bas que le seuil réglé, et
/// plafonné : dans le doute, un mot soufflé est retranscrit, jamais perdu.
pub fn hush(vad_threshold: f32) -> f32 {
    (vad_threshold / 2.0).min(0.0075)
}

pub fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a} {b}"),
    }
}

impl Ahead {
    /// Début de ce qu'il reste à transcrire.
    pub fn from(&self) -> usize {
        self.done_upto
    }

    pub fn done(&self) -> &str {
        &self.done
    }

    /// Relu, un passage revient parfois raccourci d'un coup : des mots déjà lus
    /// disparaîtraient puis reviendraient. On garde alors l'aperçu d'avant.
    pub fn steady(&mut self, text: String) -> String {
        if text.chars().count() * 10 >= self.shown.chars().count() * 7 {
            self.shown = text;
        }
        self.shown.clone()
    }

    pub fn closed(&self) -> bool {
        self.closed
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    /// Faut-il transcrire maintenant ? Oui si on vient de se taire après avoir
    /// dit quelque chose de nouveau, et que rien ne tourne déjà.
    pub fn due(&self, audio: &[f32], limit: f32) -> bool {
        if self.closed || self.running.as_ref().is_some_and(|(_, h)| !h.is_finished()) || audio.len() < PAUSE {
            return false;
        }
        let seen = self.ready.as_ref().map_or(self.done_upto, |r| r.0);
        quiet(&audio[audio.len() - PAUSE..], limit) && !quiet(&audio[seen.min(audio.len())..], limit)
    }

    pub fn started(&mut self, upto: usize, worker: JoinHandle<()>) {
        self.running = Some((upto, worker));
    }

    /// Texte de `done_upto..upto`. Un long passage terminé est acquis : l'arrêt
    /// n'aura jamais plus d'une trentaine de secondes à lire.
    pub fn store(&mut self, upto: usize, text: String) {
        let long = upto.saturating_sub(self.done_upto);
        let ended = text.ends_with(['.', '?', '!', '…']);
        if long >= FORCE || (long >= SETTLE && ended) {
            self.done = join(&self.done, &text);
            self.done_upto = upto;
            self.ready = Some((upto, String::new()));
        } else {
            self.ready = Some((upto, text));
        }
    }

    /// Une transcription en cours couvre-t-elle déjà tout ce qui a été dit ?
    /// Si oui, l'attendre est plus court que recommencer.
    pub fn take_useful(&mut self, audio: &[f32], limit: f32) -> Option<JoinHandle<()>> {
        let (upto, worker) = self.running.take()?;
        quiet(&audio[upto.min(audio.len())..], limit).then_some(worker)
    }

    /// Le texte complet, si rien n'a été dit depuis la dernière transcription.
    pub fn complete(&self, audio: &[f32], limit: f32) -> Option<String> {
        let (upto, text) = self.ready.as_ref()?;
        quiet(&audio[(*upto).min(audio.len())..], limit).then(|| join(&self.done, text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(secs: f32) -> Vec<f32> {
        (0..(secs * RATE as f32) as usize).map(|i| (i as f32 * 0.2).sin() * 0.2).collect()
    }
    fn hushed(secs: f32) -> Vec<f32> {
        vec![0.001; (secs * RATE as f32) as usize]
    }
    const LIMIT: f32 = 0.0075;

    #[test]
    fn starts_at_a_pause_and_only_after_new_speech() {
        let mut a = Ahead::default();
        assert!(!a.due(&hushed(1.0), LIMIT), "rien n'a été dit");
        let mut audio = voice(2.0);
        assert!(!a.due(&audio, LIMIT), "on parle encore");
        audio.extend(hushed(0.25));
        assert!(a.due(&audio, LIMIT));
        a.store(audio.len(), "Bonjour".into());
        audio.extend(hushed(1.0));
        assert!(!a.due(&audio, LIMIT), "déjà transcrit");
        assert_eq!(a.complete(&audio, LIMIT).as_deref(), Some("Bonjour"));
    }

    #[test]
    fn a_word_after_the_pause_is_never_dropped() {
        let mut a = Ahead::default();
        let mut audio = voice(2.0);
        audio.extend(hushed(0.25));
        a.store(audio.len(), "Bonjour".into());
        // 60 ms à peine au-dessus du silence suffisent à tout relire.
        audio.extend(vec![0.009; RATE * 60 / 1000]);
        audio.extend(hushed(0.25));
        assert_eq!(a.complete(&audio, LIMIT), None);
        assert!(a.due(&audio, LIMIT));
        assert_eq!(a.from(), 0);
    }

    #[test]
    fn long_dictations_settle_sentence_by_sentence() {
        let mut a = Ahead::default();
        a.store(13 * RATE, "Pas encore finie".into());
        assert_eq!(a.from(), 0);
        a.store(14 * RATE, "Première phrase.".into());
        assert_eq!((a.from(), a.done()), (14 * RATE, "Première phrase."));
        a.store(20 * RATE, "Puis la suite".into());
        assert_eq!(a.complete(&hushed(20.5), LIMIT).as_deref(), Some("Première phrase. Puis la suite"));
        a.store(39 * RATE, "sans point".into());
        assert_eq!(a.from(), 39 * RATE);
    }

    #[test]
    fn a_closed_dictation_starts_nothing() {
        let mut a = Ahead::default();
        let mut audio = voice(1.0);
        audio.extend(hushed(0.3));
        a.close();
        assert!(!a.due(&audio, LIMIT));
        assert_eq!(hush(0.4), 0.0075);
    }

    #[test]
    fn silence_around_the_voice_is_cut() {
        let audio = [hushed(5.0), voice(1.0), hushed(3.0)].concat();
        let kept = voiced(&audio, 0.015).len() as f32 / RATE as f32;
        assert!((1.9..2.1).contains(&kept), "{kept}");
        assert_eq!(voiced(&hushed(2.0), 0.015).len(), 2 * RATE);
    }

    #[test]
    fn words_already_shown_do_not_vanish() {
        let mut a = Ahead::default();
        assert_eq!(a.steady("Ouvre Telegram et écris".into()), "Ouvre Telegram et écris");
        assert_eq!(a.steady("Ouvre".into()), "Ouvre Telegram et écris");
        assert_eq!(a.steady("Ouvre Telegram, écris à Paul".into()), "Ouvre Telegram, écris à Paul");
    }
}
