//! Pictogrammes 20 px, trait de 1,5.

use rune::Icon;

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        $(pub static $name: Icon = Icon {
            name: concat!("flash-", stringify!($name)),
            view: 20.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };)*
    };
}

icons! {
    ALERT = r#"<circle cx="10" cy="10" r="7.200"/><path d="M10 6v5M10 13.800v.1"/>"#;
    HOME = r#"<path d="M3 9v2M6.5 6v8M10 3.5v13M13.5 7v6M17 9v2"/>"#;
    HISTORY = r#"<path d="M3.5 10a6.5 6.5 0 1 0 2-4.7L3.5 7.2M3.5 3.8v3.4h3.4M10 6.5V10l2.5 1.6"/>"#;
    SESSIONS = r#"<path d="M3 4.5h14v9H9.5L6 16.5v-3H3zM6.5 8h7M6.5 10.5h4"/>"#;
    MODELS = r#"<path d="M10 2.8l6.5 3.4L10 9.6 3.5 6.2zM3.5 10L10 13.4 16.5 10M3.5 13.8L10 17.2l6.5-3.4"/>"#;
    SETTINGS = r#"<path d="M3 6h7M14 6h3M3 14h3M10 14h7"/><circle cx="12" cy="6" r="2"/><circle cx="8" cy="14" r="2"/>"#;
    SEARCH = r#"<circle cx="9" cy="9" r="5.2"/><path d="M13 13l3.8 3.8"/>"#;
    FILE = r#"<path d="M5 2.8h6.5L15 6.3v10.9H5zM11.2 2.8v3.8H15M8 13v-2M10 14v-4M12 13v-2"/>"#;
    COPY = r#"<rect x="7" y="7" width="9.5" height="10" rx="2"/><path d="M13 7V5a2 2 0 0 0-2-2H5.500a2 2 0 0 0-2 2v6.500a2 2 0 0 0 2 2H7"/>"#;
    CHECK = r#"<path d="M4 10.500l4 4 8-9"/>"#;
    UP = r#"<path d="M10 16.500V4M5.500 8.500L10 4l4.500 4.500"/>"#;
    DOWNLOAD = r#"<path d="M10 3v9.500M6 9l4 4 4-4M3.500 16.500h13"/>"#;
    FOLDER = r#"<path d="M3 5.500a1.500 1.500 0 0 1 1.500-1.500H8l2 2h5.500A1.500 1.500 0 0 1 17 7.500v7a1.500 1.500 0 0 1-1.500 1.500h-11A1.500 1.500 0 0 1 3 14.500z"/>"#;
    RIGHT = r#"<path d="M8 5l5 5-5 5"/>"#;
    DOWN = r#"<path d="M5 8l5 5 5-5"/>"#;
    MIC = r#"<rect x="7.500" y="2.500" width="5" height="9" rx="2.500"/><path d="M4.500 9.500a5.500 5.500 0 0 0 11 0M10 15v2.500"/>"#;
    KEYBOARD = r#"<rect x="2.500" y="5" width="15" height="10" rx="2"/><path d="M6 8.500h.01M9 8.500h.01M12 8.500h.01M14.500 8.500h.01M7 12h6"/>"#;
    PILOT = r#"<path d="M4.500 3.500l11 5-4.600 1.700L9 15zM12 12.500l4 4"/>"#;
    PLAY = r#"<path d="M6.500 4l9 6-9 6z"/>"#;
    PAUSE = r#"<path d="M7 4.5v11M13 4.5v11"/>"#;
    PALETTE = r#"<path d="M10 3a7 7 0 1 0 0 14c1.200 0 1.500-.9 1.100-1.700-.6-1.200.1-2.300 1.400-2.300H14a3 3 0 0 0 3-3c0-4-3.200-7-7-7z"/><path d="M6.500 9h.01M9 6.300h.01M12.800 7h.01"/>"#;
    SOUND = r#"<path d="M3.500 8v4H6l4 3.500v-11L6 8zM13 7.500a3.500 3.500 0 0 1 0 5M15.200 5a7 7 0 0 1 0 10"/>"#;
    SYSTEM = r#"<rect x="2.500" y="3.500" width="15" height="10" rx="1.500"/><path d="M7 17h6M10 13.500V17"/>"#;
    PEN = r#"<path d="M4 16l.8-3.300L13.500 4l2.500 2.500-8.700 8.700zM11.500 6l2.500 2.500"/>"#;
    CLOSE = r#"<path d="M5.5 5.5l9 9M14.5 5.5l-9 9"/>"#;
}
