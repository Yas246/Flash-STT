//! La main de celui qui pilote : un curseur à lui, qui va vers ce qu'il touche
//! avant de le toucher, et une note pour une réponse trop longue pour la bande.
//! Comme la bande, ils laissent passer les clics.

use rune::{Color, Cx, El, LiveRegion, col, el, row, text};

use super::icons;
use super::kit::glyph;
use super::theme::{self, Style, Theme};

pub const SIZE: (f32, f32) = (52.0, 52.0);
/// La pointe du curseur dans sa petite fenêtre.
pub const TIP: (f32, f32) = (14.0, 13.0);
pub const NOTE: (f32, f32) = (396.0, 320.0);
const EDGE: f32 = 18.0;

#[derive(Default)]
pub struct Mark {
    pub accent: String,
    pub theme: String,
    pub look: Style,
    pub said: String,
}

impl Mark {
    pub fn new() -> Self {
        Self { accent: "blue".into(), theme: "system".into(), ..Self::default() }
    }
    fn theme(&self, dark: bool) -> Theme {
        theme::wear(self.look);
        Theme::new(theme::is_dark(&self.theme, dark), &self.accent)
    }
}

/// Le fond et le trait tranchent l'un avec l'autre : il se voit sur tout.
pub fn pointer(s: &Mark, cx: &mut Cx<Mark>) -> El {
    hand(&s.theme(cx.system_dark()))
}

pub fn hand(t: &Theme) -> El {
    el().w_full().h_full().child(
        row()
            .key("pointer")
            .a11y_hidden()
            .absolute(TIP.0 - 6.0, TIP.1 - 5.0)
            .size(32.0, 32.0)
            .center()
            .radius(16.0)
            .fill(t.accent)
            .border(2.0, Color::WHITE)
            .shadow(2.0, 8.0, Color::BLACK.alpha(0.35))
            .child(glyph(&icons::PILOT, 20.0, t.on_accent)),
    )
}

pub fn note(s: &Mark, cx: &mut Cx<Mark>) -> El {
    page(&s.theme(cx.system_dark()), &s.said)
}

pub fn page(t: &Theme, said: &str) -> El {
    col().w_full().h_full().px(EDGE).py(EDGE).child(
        col()
            .key("note")
            .role("status")
            .live_region(LiveRegion::Polite)
            .w_full()
            .px(18.0)
            .py(15.0)
            .radius(t.radius.max(3.0))
            .fill(t.surface)
            .border(t.edge.max(1.0), t.line)
            .shadow(3.0, 14.0, Color::BLACK.alpha(0.3))
            .child(text(said.to_string()).key("said").w_full().font(theme::label()).color(t.ink).wrap().max_lines(10)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn a_long_answer_stays_in_its_note() {
        for look in Style::ALL {
            let said = "Léa propose une randonnée en juin et demande si tu viens. ".repeat(12);
            let mut rt = Runtime::new(Mark { look, said, ..Mark::new() }, note, NOTE, Env::new(true, 2.0));
            rt.frame(0.0);
            let r = rt.elements().into_iter().find(|e| e.path.ends_with("note")).unwrap().rect;
            assert!(r[1] + r[3] <= NOTE.1 - 14.0, "{look:?} : {r:?}");
        }
    }
}
