//! L'interface tournée sans fenêtre : chaque scène, à trois tailles et dans
//! les deux thèmes, plus les règles de design à ne pas perdre.

use rune::{Env, Runtime, Shortcut};

use super::samples::SCENES;
use super::theme::{ACCENTS, Theme};
use super::{Ui, shell};
use crate::models;
use crate::settings::Settings;

fn scene(name: &str, look: &str, theme: &str, size: (f32, f32)) -> Runtime<Ui> {
    let mut s = Ui::new(Settings::default());
    let (_, fill) = SCENES.iter().find(|(n, _)| *n == name).expect("scène connue");
    fill(&mut s);
    s.s.look = look.into();
    s.s.theme = theme.into();
    let mut rt = Runtime::new(s, shell::view, size, Env::new(true, 2.0));
    for i in 0..40 {
        rt.frame(f64::from(i) * 0.05);
    }
    rt
}

fn shown(rt: &Runtime<Ui>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

/// Chaque scène à trois tailles, dans une apparence et les deux thèmes.
fn every_scene_fits(look: &str) {
    for (name, _) in SCENES {
        for (size, theme) in [((680.0, 520.0), "light"), ((680.0, 520.0), "dark"), ((1040.0, 720.0), "light"), ((1600.0, 1000.0), "dark")] {
            let rt = scene(name, look, theme, size);
            let texts = shown(&rt);
            assert!(texts.len() >= 2, "{name} est vide");
            assert!(!texts.iter().any(|t| t.contains('—')), "{name} : tiret cadratin");
            for e in rt.elements() {
                let Some(label) = e.text.as_deref().filter(|t| !t.is_empty()) else { continue };
                // La ligne dictée dépasse exprès à gauche.
                let [x, _, w, _] = e.rect;
                assert!(x + w <= size.0 + 1.0, "{look}, {name} {size:?} : « {label} » sort à droite ({x} + {w})");
            }
        }
    }
}

#[test]
fn every_scene_fits_net() {
    every_scene_fits("net");
}
#[test]
fn every_scene_fits_cahier() {
    every_scene_fits("cahier");
}
#[test]
fn every_scene_fits_contraste() {
    every_scene_fits("contraste");
}

#[test]
fn preview_line_has_the_words_and_no_scrollbar() {
    let rt = scene("preview", "net", "dark", (680.0, 520.0));
    assert!(shown(&rt).iter().any(|t| t.trim_end().ends_with("on passe")));
    assert!(!rt.elements().iter().any(|e| e.role == "scrollbar" && e.path.contains("stage")));
}

#[test]
fn five_accents_each_tint_the_voice() {
    assert_eq!(ACCENTS.len(), 5);
    let voices: Vec<_> = ACCENTS.iter().map(|a| format!("{:?}", Theme::new(true, a.0).accent)).collect();
    for (i, v) in voices.iter().enumerate() {
        assert!(!voices[..i].contains(v), "deux accents ont la même couleur");
    }
}

#[test]
fn preview_is_on_and_nemotron_is_offered_as_gguf() {
    assert!(Settings::default().partial_preview);
    let all = models::catalog();
    assert!(all.iter().any(|m| m.id.contains("nemotron") && m.id.ends_with(".gguf")));
    assert!(!all.iter().any(|m| m.id.contains("onnx")));
}

#[test]
fn saved_shortcuts_are_understood() {
    let s = Settings::default();
    for combo in [s.hotkey.as_str(), s.hotkey_session.as_str(), "ctrl+shift+space", "super+space", "alt+f9", "ctrl+shift+p", "escape"] {
        assert!(combo.parse::<Shortcut>().is_ok(), "{combo}");
    }
}

#[test]
fn introduction_moves_on_only_when_each_thing_is_done() {
    use super::Download;
    use super::welcome::{Step, Welcome};
    let mut s = Ui::new(Settings::default());
    assert_eq!(s.step(), None);
    s.welcome = Some(Welcome::default());
    s.can_type = false;
    assert_eq!(s.step(), Some(Step::Look), "l'apparence se demande avant tout");
    s.downloads.insert(s.s.model_name.clone(), Download::default());
    assert_eq!(s.step(), Some(Step::Look), "un téléchargement en route ne répond pas à sa place");
    s.downloads.clear();
    s.save(|x| x.look = "cahier".into());
    assert_eq!(s.step(), Some(Step::Look), "on peut en essayer plusieurs");
    s.welcome.as_mut().unwrap().looked = true;
    assert_eq!(s.step(), Some(Step::Model));
    let id = s.s.model_name.clone();
    s.downloads.insert(id.clone(), Download::default());
    assert_eq!(s.step(), Some(Step::Mic), "le reste se fait pendant le téléchargement");
    s.welcome.as_mut().unwrap().heard = true;
    s.pressed();
    assert_eq!(s.step(), Some(Step::Key), "un appui pour parler, un pour écrire");
    s.pressed();
    assert_eq!(s.step(), Some(Step::Type));
    s.can_type = true;
    assert_eq!(s.step(), Some(Step::Say));
    s.on_said("  ");
    assert!(s.welcome.as_ref().unwrap().mute && s.welcome.as_ref().unwrap().said.is_none());
    s.on_said("Bonjour.");
    assert_eq!(s.step(), Some(Step::Say), "sa phrase reste à l'écran");
    s.welcome.as_mut().unwrap().kept = true;
    s.on_said("Ouvre la porte.");
    assert_eq!(s.step(), Some(Step::Order));
    // Le bug du 2026-12-26 : introduction fermée, le raccourci restait muet.
    use crate::controller::Lesson;
    for w in [Welcome::default(), s.welcome.clone().unwrap()] {
        let kept = s.welcome.replace(w);
        assert_ne!(s.lesson(true), Lesson::None);
        assert_eq!(s.lesson(false), Lesson::None, "hors de l'introduction, le raccourci dicte");
        s.welcome = kept;
    }
    s.on_opened("Calculatrice");
    assert_eq!(s.step(), Some(Step::Start), "le démarrage avec la machine se demande, il ne s'impose pas");
    s.autostart = true;
    assert_eq!(s.step(), Some(Step::End), "déjà réglé, on ne demande rien");
    s.autostart = false;
    s.welcome.as_mut().unwrap().started = true;
    assert_eq!(s.step(), Some(Step::End));
    // Téléchargement abandonné : on revient au choix du modèle.
    s.downloads.clear();
    assert_eq!(s.step(), Some(Step::Model));
}

/// Essayer les apparences au clavier : le focus et les aperçus restent en
/// place quand toute la page change autour d'eux.
#[test]
fn looks_are_tried_without_losing_ones_place() {
    use rune::{Key, KeyEvent, Mods};
    let mut rt = scene("welcome-look", "cahier", "light", (1040.0, 720.0));
    let at = |rt: &Runtime<Ui>| rt.elements().into_iter().find(|e| e.path.ends_with("looks/net")).map(|e| e.rect).unwrap();
    let before = at(&rt);
    let mut now = 2.0;
    let mut press = |rt: &mut Runtime<Ui>, key| {
        rt.key(KeyEvent { key, mods: Mods::default() });
        now += 0.05;
        rt.frame(now);
    };
    for _ in 0..6 {
        if rt.elements().iter().any(|e| e.focused && e.path.contains("looks/")) {
            break;
        }
        press(&mut rt, Key::Tab);
    }
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.s.look, "net");
    let moved = at(&rt)[1] - before[1];
    assert!(moved.abs() < 2.0, "les aperçus bougent de {moved}");
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.s.look, "contraste", "le focus a suivi");
    assert_eq!(rt.state.step(), Some(super::welcome::Step::Look));
}

#[test]
fn settings_parts_and_shortcut_capture_work_from_the_keyboard() {
    use rune::{Key, KeyEvent, Mods};
    use super::{DICTATES, Tab};
    let mut rt = scene("hotkeys", "net", "light", (1040.0, 720.0));
    // Le premier élément de ce nom : ici, le raccourci pour dicter.
    let click = |rt: &mut Runtime<Ui>, name: &str| {
        let path = rt.elements().into_iter().map(|e| e.path).find(|p| p.rsplit('/').next() == Some(name)).expect("élément affiché");
        rt.click(&path);
    };
    let mut now = 2.0;
    let mut settle = |rt: &mut Runtime<Ui>| {
        for _ in 0..10 {
            now += 0.05;
            rt.frame(now);
        }
    };
    click(&mut rt, "change");
    settle(&mut rt);
    assert_eq!(rt.state.capture, Some(DICTATES));
    // La capture a le focus : la combinaison lui arrive sans autre clic.
    rt.key(KeyEvent { key: Key::Function(9), mods: Mods { alt: true, ..Mods::default() } });
    settle(&mut rt);
    assert_eq!((rt.state.capture, dictates(&rt.state.s)), (None, "alt+f9"));
    click(&mut rt, "change");
    settle(&mut rt);
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    settle(&mut rt);
    assert_eq!((rt.state.capture, dictates(&rt.state.s)), (None, "alt+f9"));
    // Maj seule écrirait une majuscule ; avec Cmd, c'est un vrai raccourci.
    click(&mut rt, "change");
    settle(&mut rt);
    rt.key(KeyEvent { key: Key::Text("A".into()), mods: Mods { shift: true, ..Mods::default() } });
    settle(&mut rt);
    assert_eq!(rt.state.capture, Some(DICTATES));
    rt.key(KeyEvent { key: Key::Command('j'), mods: Mods { shift: true, logo: true, ..Mods::default() } });
    settle(&mut rt);
    assert_eq!((rt.state.capture, dictates(&rt.state.s)), (None, "shift+super+j"));
    click(&mut rt, "Dicter");
    settle(&mut rt);
    rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
    if cfg!(target_os = "macos") {
        settle(&mut rt);
        assert_eq!(rt.state.tab, Tab::Pilot);
        rt.key(KeyEvent { key: Key::Down, mods: Mods::default() });
    }
    settle(&mut rt);
    assert_eq!(rt.state.tab, Tab::Text);
    rt.update(|s, _| s.s.insertion_mode = crate::settings::InsertionMode::ClipboardOnly);
    settle(&mut rt);
    // Tab entre dans les façons d'écrire par celle qui est choisie.
    rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
    rt.key(KeyEvent { key: Key::Up, mods: Mods::default() });
    settle(&mut rt);
    assert_eq!(rt.state.s.insertion_mode, crate::settings::InsertionMode::Direct);
}

/// Le 2026-12-26, la fin de l'introduction glissait et sautait d'une étape à
/// l'autre.
#[test]
fn end_of_introduction_stays_still() {
    for look in ["cahier", "net", "contraste"] {
        for size in [(1040.0, 720.0), (680.0, 520.0)] {
            let mut places = Vec::new();
            for scene in ["welcome-say", "welcome-said", "welcome-order", "welcome-start", "welcome-end"] {
                let mut s = Ui::new(Settings::default());
                SCENES.iter().find(|(n, _)| *n == scene).unwrap().1(&mut s);
                s.s.look = look.into();
                if let Some(w) = &mut s.welcome {
                    // Une phrase courte : une longue a le droit de prendre sa place.
                    w.said = w.said.as_ref().map(|_| "Bonjour à tous.".into());
                }
                let mut rt = Runtime::new(s, shell::view, size, Env::new(false, 2.0));
                for i in 0..20 {
                    rt.frame(f64::from(i) * 0.1);
                }
                let at = |name: &str| rt.elements().into_iter().find(|e| e.path.rsplit('/').next() == Some(name)).map(|e| e.rect[1]);
                places.push((at("about"), if look == "cahier" { at("acts") } else { None }));
            }
            assert!(places[0].0.is_some());
            assert!(places.iter().all(|p| *p == places[0]), "{look} {size:?} : {places:?}");
        }
    }
}

fn dictates(s: &crate::settings::Settings) -> &str {
    if cfg!(target_os = "macos") { &s.hotkey_dictate } else { &s.hotkey }
}
