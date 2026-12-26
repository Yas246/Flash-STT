//! Tout ce qui dépend du système : frappe simulée, collage, sons, heure
//! locale. Le reste de l'app ne connaît que ces fonctions.

use std::time::Duration;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as sys;
#[cfg(target_os = "macos")]
pub mod screen;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use self::windows as sys;

#[cfg(not(any(windows, target_os = "macos")))]
mod other;
#[cfg(not(any(windows, target_os = "macos")))]
use other as sys;

#[cfg(not(windows))]
mod unix;

/// Le son du PC (ce qui sort des haut-parleurs) peut-il être capté ?
pub const PC_SOUND: bool = cfg!(windows);

/// Message affiché quand le système refuse la frappe simulée.
pub const TYPING_BLOCKED: &str =
    "Texte copié. Pour qu'il s'écrive tout seul, autorise Flash STT dans Réglages Système > Confidentialité et sécurité > Accessibilité.";

/// Date et heure locales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[cfg(windows)]
pub use sys::{first_instance, local_now, on_second_launch, play_wav, utc_to_local};
#[cfg(not(windows))]
pub use unix::{local_now, play_wav, utc_to_local};

/// Rune s'occupe déjà de l'instance unique hors Windows.
#[cfg(not(windows))]
pub fn first_instance(_: &str) -> bool {
    true
}
#[cfg(not(windows))]
pub fn on_second_launch(_: &str, _: impl Fn() + Send + 'static) {}

/// Le système laisse-t-il l'app écrire dans les autres ?
pub fn can_type() -> bool {
    sys::can_type()
}

/// Demande cet accord : le système inscrit l'app dans sa liste et l'explique.
pub fn ask_to_type() {
    sys::ask_to_type();
}

/// Flash STT est l'app qu'on regarde.
pub fn in_front() -> bool {
    sys::in_front()
}

/// La fenêtre des réglages système, vue depuis la bande qui la suit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Settings {
    Closed,
    /// Ouverte, mais une autre fenêtre est devant.
    Behind,
    /// Devant : gauche, haut, largeur, hauteur, en points de l'écran.
    Front([f64; 4]),
}

/// L'app à glisser dans la liste des autorisations, là où ce geste existe.
#[cfg(target_os = "macos")]
pub fn app_to_drag() -> Option<std::path::PathBuf> {
    sys::app_bundle().filter(|_| sys::takes_drop())
}
#[cfg(not(target_os = "macos"))]
pub fn app_to_drag() -> Option<std::path::PathBuf> {
    None
}
#[cfg(target_os = "macos")]
pub use sys::{forget_old_grant, mouse_down, on_launch, settings_window};
#[cfg(not(target_os = "macos"))]
pub use elsewhere::{forget_old_grant, mouse_down, settings_window};
#[cfg(not(target_os = "macos"))]
mod elsewhere {
    pub fn forget_old_grant() {}
    pub fn mouse_down() -> bool {
        false
    }
    pub fn settings_window() -> super::Settings {
        super::Settings::Closed
    }
}

/// Ouvre la page des réglages système qui donne accès au micro.
pub fn open_mic_settings() {
    sys::open_mic_settings();
}

/// Ouvre la page des réglages système qui donne cet accord.
pub fn open_typing_settings() {
    sys::open_typing_settings();
}

/// Les apps installées. Assez rapide pour être refait souvent (≈ 0,1 s).
pub fn list_apps() -> Vec<crate::command::App> {
    sys::list_apps()
}

pub fn open_app(target: &str) -> Result<(), String> {
    sys::open_app(target)
}

/// Exécute ces ordres l'un après l'autre et s'arrête au premier qui échoue.
/// Rend ce que le dernier a fait.
#[cfg(target_os = "macos")]
pub fn carry_out(all: &[crate::command::Order]) -> Result<(String, &'static str), String> {
    use crate::command::Order;
    if all.iter().any(Order::needs_access) && !can_type() {
        return Err("Pour agir dans tes apps, autorise Flash STT dans Réglages Système > Confidentialité et sécurité > Accessibilité.".into());
    }
    let mut told = (String::new(), "");
    for (i, order) in all.iter().enumerate() {
        told = order.told();
        match order {
            Order::Open(app) => {
                open_app(&app.target)?;
                if i + 1 < all.len() {
                    screen::wait_for(app)?;
                }
            }
            Order::Quit(app) => screen::quit(app)?,
            Order::Click(name) => told.0 = screen::click(name)?,
            Order::Write(text) => insert_direct(text)?,
            Order::Press(key) => screen::press(*key)?,
            Order::Shortcut(what) => screen::shortcut(*what)?,
            Order::Volume(change) => screen::volume(*change)?,
            Order::Search(url, _) => screen::browse(url)?,
        }
        if i + 1 < all.len() {
            // Le temps que l'app réagisse avant la suite.
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    Ok(told)
}
#[cfg(not(target_os = "macos"))]
pub fn carry_out(all: &[crate::command::Order]) -> Result<(String, &'static str), String> {
    let mut told = (String::new(), "");
    for order in all {
        if let crate::command::Order::Open(app) = order {
            open_app(&app.target)?;
            told = order.told();
        }
    }
    Ok(told)
}

/// Colle le presse-papier dans l'app au focus (Ctrl+V, ou Cmd+V sur Mac).
pub fn paste_clipboard() -> Result<(), String> {
    sys::paste_clipboard()
}

pub fn to_utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Tape le texte au clavier, unité UTF-16 par unité (accents et emoji inclus),
/// sans jamais toucher au presse-papier.
pub fn insert_direct(text: &str) -> Result<(), String> {
    for (i, group) in sys::keystrokes(&to_utf16_units(text)).into_iter().enumerate() {
        sys::type_units(&group)?;
        // Respiration régulière : laisse les apps à l'autocomplétion traiter le flux.
        if i % 16 == 15 {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    Ok(())
}

/// Coupe en caractères entiers : une paire de substitution (emoji) doit
/// partir dans un seul événement, sinon elle arrive illisible.
#[cfg_attr(windows, allow(dead_code))]
fn whole_chars(units: &[u16]) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = Vec::new();
    for &u in units {
        match out.last_mut() {
            Some(last) if (0xDC00..0xE000).contains(&u) && last.len() == 1 && (0xD800..0xDC00).contains(&last[0]) => {
                last.push(u);
            }
            _ => out.push(vec![u]),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_and_accents_encode_to_utf16() {
        assert_eq!(to_utf16_units("ca"), vec![99u16, 97u16]);
        assert_eq!(to_utf16_units("ça").len(), 2);
        assert_eq!(to_utf16_units(""), Vec::<u16>::new());
    }

    #[test]
    fn emoji_becomes_one_surrogate_pair() {
        assert_eq!(to_utf16_units("🎉"), vec![0xD83C_u16, 0xDF89_u16]);
        assert_eq!(whole_chars(&to_utf16_units("é🎉a")), vec![vec![0xE9], vec![0xD83C, 0xDF89], vec![97]]);
    }

    #[test]
    fn local_time_is_plausible() {
        let t = local_now();
        assert!(t.year >= 2025 && (1..=12).contains(&t.month) && t.hour < 24, "{t:?}");
        // 2026-01-15 12:00:00 UTC : à moins d'un jour près partout sur Terre.
        let l = utc_to_local(1_768_478_400);
        assert_eq!((l.year, l.month), (2026, 1));
        assert!((14..=16).contains(&l.day));
    }
}
