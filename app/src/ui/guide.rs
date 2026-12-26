//! L'autorisation du Mac, d'un geste : l'app à glisser dans la liste
//! Accessibilité. La tuile est dans la page et dans une petite bande qui suit
//! la fenêtre Réglages Système, pour que le départ et l'arrivée du geste
//! soient toujours visibles ensemble.

use std::path::PathBuf;

use rune::{Cursor, Cx, DragItem, El, Pixels, col, el, row, text};

use super::icons;
use super::kit::glyph;
use super::theme::{self, Style, Theme};

/// Avec la place de l'ombre autour.
pub const SIZE: (f32, f32) = (396.0, 132.0);
pub const EDGE: f32 = 18.0;

pub struct Guide {
    pub app: Option<PathBuf>,
    pub accent: String,
    pub theme: String,
    pub look: Style,
}

impl Guide {
    pub fn new(app: Option<PathBuf>) -> Self {
        Self { app, accent: "blue".into(), theme: "system".into(), look: Style::default() }
    }
}

thread_local! {
    static ICON: Option<Pixels> = crate::host::decode_png(include_bytes!("../../icons/128x128@2x.png")).map(|(w, h, px)| Pixels::from_rgba(w, h, px));
}

/// L'app elle-même, à prendre et à lâcher dans la liste.
pub fn tile(t: &Theme, app: &std::path::Path) -> El {
    let app = app.to_path_buf();
    let back = t.surface;
    let icon = el().key("icon").a11y_hidden().size(26.0, 26.0);
    row()
        .key("tile")
        .label("Flash STT, à glisser dans la liste Accessibilité")
        .h(42.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(t.round)
        .fill(t.surface)
        .border(t.edge.max(1.0), t.line)
        .hover(t.hover)
        .cursor(Cursor::Grab)
        .child(match ICON.with(Clone::clone) {
            Some(px) => icon.pixels(&px),
            None => icon,
        })
        .child(text("Flash STT").key("name").font(theme::strong()).color(t.ink))
        .drag_out_any(move || Some(DragItem::new().file(&app).opaque(back)))
}

pub fn view(s: &Guide, cx: &mut Cx<Guide>) -> El {
    theme::wear(s.look);
    let t = Theme::new(theme::is_dark(&s.theme, cx.system_dark()), &s.accent);
    let r = t.radius.max(3.0);
    el().w_full().h_full().child(
        col()
            .key("guide")
            .absolute(EDGE, EDGE)
            .size(SIZE.0 - EDGE * 2.0, SIZE.1 - EDGE * 2.0)
            .px(12.0)
            .py(11.0)
            .gap(9.0)
            .radius(r)
            .fill(t.page)
            .border(t.edge.max(1.0), t.line)
            .shadow(3.0, 14.0, rune::Color::BLACK.alpha(0.3))
            .child(
                row()
                    .key("say")
                    .gap(8.0)
                    .center_y()
                    .child(glyph(&icons::UP, 17.0, t.accent))
                    .child(text("Glisse Flash STT dans la liste au-dessus").key("words").font(theme::label()).color(t.ink)),
            )
            .children(s.app.as_deref().map(|app| tile(&t, app).w_full())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn the_tile_leaves_the_window_with_the_app() {
        for look in Style::ALL {
            let s = Guide { look, ..Guide::new(Some("/Applications/Flash STT.app".into())) };
            let mut rt = Runtime::new(s, view, SIZE, Env::new(true, 2.0));
            rt.frame(0.0);
            let words = rt.elements().into_iter().find(|e| e.path.ends_with("say/words")).unwrap().rect;
            assert!(words[0] + words[2] <= SIZE.0 - EDGE - 12.0, "{look:?} : la phrase dépasse");
            let (x, y) = rt.find("tile").unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_move(x, y - 20.0);
            assert!(rt.events.iter().any(|e| e.starts_with("drag-out ")), "{:?}", rt.events);
        }
    }
}
