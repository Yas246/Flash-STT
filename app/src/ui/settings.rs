//! Réglages, rangés selon ce qu'on veut changer : comment on dicte, où va le
//! texte, ce qu'on entend, ce qu'on voit, la place prise sur l'ordinateur,
//! puis l'aide et les données.

use rune::{Cursor, El, FileDialogOptions, FocusGroupAxis, Icon, KeyEvent, Orientation, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, SegmentedControl};

use super::kit::{Choice, Look, Range, button, bytes, choice, frame, glyph, group, keycaps, note, pad, select, setting, slider, switch, wide};
use super::theme::{self, ACCENTS};
use super::{Confirm, Hotkey, MACHINE, Tab, Ui, icons, looks};
use crate::settings::{InsertionMode, RecordMode};
use crate::sounds::SoundKind;

struct Part {
    tab: Tab,
    name: &'static str,
    /// Le nom quand la place manque.
    short: &'static str,
    icon: &'static Icon,
}

const PARTS: &[Part] = &[
    Part { tab: Tab::Dictate, name: "Dicter", short: "Dicter", icon: &icons::KEYBOARD },
    #[cfg(target_os = "macos")]
    Part { tab: Tab::Pilot, name: "Piloter", short: "Piloter", icon: &icons::PILOT },
    Part { tab: Tab::Text, name: "Texte", short: "Texte", icon: &icons::PEN },
    Part { tab: Tab::Audio, name: "Micro et sons", short: "Micro", icon: &icons::MIC },
    Part { tab: Tab::Look, name: "Apparence", short: "Apparence", icon: &icons::PALETTE },
    Part { tab: Tab::System, name: "Système", short: "Système", icon: &icons::SYSTEM },
    Part { tab: Tab::Help, name: "Aide et données", short: "Aide", icon: &icons::FOLDER },
];
/// Largeur de la liste des parties, quand elle est à gauche.
const LIST: f32 = 212.0;
const POSITIONS: [[(&str, &str); 3]; 2] = [
    [("top-left", "En haut à gauche"), ("top-center", "En haut au centre"), ("top-right", "En haut à droite")],
    [("bottom-left", "En bas à gauche"), ("bottom-center", "En bas au centre"), ("bottom-right", "En bas à droite")],
];

pub fn view(s: &Ui, l: &Look, layer: &mut Vec<El>) -> El {
    let beside = wide(l);
    // Le contenu se mesure sur la place qu'il a vraiment.
    let inner = Look { t: l.t, k: l.t.kit(), width: if beside { l.width - LIST } else { l.width } };
    let i = &inner;
    let parts = match s.tab {
        Tab::Dictate => dictate(s, i, layer),
        #[cfg(target_os = "macos")]
        Tab::Pilot => pilot(s, i),
        #[cfg(not(target_os = "macos"))]
        Tab::Pilot => Vec::new(),
        Tab::Text => insertion(s, i),
        Tab::Audio => audio(s, i, layer),
        Tab::Look => look(s, i),
        Tab::System => system(s, i, layer),
        Tab::Help => help(s, i, layer),
    };
    let name = PARTS.iter().find(|p| p.tab == s.tab).map_or("", |p| p.name);
    // Une clé par partie : chacune s'ouvre en haut.
    let content = col()
        .key(name)
        .role("tabpanel")
        .label(name)
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().key("page").w_full().max_w(super::kit::MEASURE + pad(i) * 2.0).px(pad(i)).pt(24.0).pb(40.0).gap(28.0).children(parts));
    let body = if beside {
        row().key("body").grow(1.0).min_h(0.0).w_full().child(list(s, l)).child(content.h_full())
    } else {
        col().key("body").grow(1.0).min_h(0.0).w_full().child(tabs(s, l)).child(content.w_full())
    };
    frame(l, "settings", "Réglages", "", Vec::new(), body)
}

/// Les parties en colonne, alignées sur le titre de la page.
fn list(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let room = 10.0;
    col()
        .key("parts")
        .role("tablist")
        .label("Parties des réglages")
        .orientation(Orientation::Vertical)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .w(LIST)
        .h_full()
        .pl(pad(l) - room)
        .pr(12.0)
        .pt(17.0)
        .gap(2.0)
        .border_sides([0.0, if t.ruled() { 0.0 } else { t.edge }, 0.0, 0.0], t.line)
        .children(PARTS.iter().map(|p| {
            let on = s.tab == p.tab;
            let ink = if on { t.ink } else { t.muted };
            part(l, p, on)
                .w_full()
                .h(36.0)
                .px(room)
                .gap(10.0)
                .center_y()
                .radius(t.round)
                .fill(match (on, t.ruled()) {
                    (false, _) => t.hover.alpha(0.0),
                    (true, true) => t.hover,
                    (true, false) => t.picked(),
                })
                .child(glyph(p.icon, 18.0, if on { t.accent } else { ink }))
                .child(text(p.name).key("name").font(if on { theme::strong() } else { theme::label() }).color(ink))
        }))
}

/// Les mêmes en ligne, quand la fenêtre est étroite.
fn tabs(s: &Ui, l: &Look) -> El {
    let t = &l.t;
    let room = 10.0;
    row()
        .key("parts")
        .role("tablist")
        .label("Parties des réglages")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .w_full()
        .px(pad(l) - room)
        .gap(2.0)
        .border_sides([0.0, 0.0, t.edge, 0.0], t.line)
        .children(PARTS.iter().map(|p| {
            let on = s.tab == p.tab;
            part(l, p, on).child(
                col()
                    .key("in")
                    .px(room)
                    .pt(10.0)
                    .gap(7.0)
                    .child(text(p.short).key("name").font(if on { theme::strong() } else { theme::label() }).color(if on { t.ink } else { t.muted }))
                    .child(el().key("mark").w_full().h(3.0).fill(if on { t.accent } else { t.accent.alpha(0.0) })),
            )
        }))
}

fn part(l: &Look, p: &Part, on: bool) -> El {
    let tab = p.tab;
    row()
        .key(p.short)
        .role("tab")
        .label(p.name)
        .checked(on)
        .focusable(true)
        .focus_selected(on)
        .cursor(Cursor::Pointer)
        .hover(l.t.hover)
        .focus_ring(2.0, -2.0, l.t.accent)
        .on_press(move |s: &mut Ui| s.open_tab(tab))
}

/// Deux ou trois façons de faire la même chose : un seul réglage, donc une
/// seule rangée, sans filet entre les choix.
fn ways(key: &'static str, label: &str, all: Vec<El>) -> El {
    col().key(key).role("radiogroup").label(label).focus_group().w_full().py(6.0).children(all)
}

/// Un des choix de `ways` : Tab arrive sur celui qui est pris, les flèches en changent.
fn way(l: &Look, key: &'static str, on: bool, name: &str, desc: &str, pick: impl Fn(&mut Ui, &mut Tx) + 'static) -> El {
    choice(l, key, on, name, desc, pick).py(7.0).focusable(true).focus_selected(on)
}

fn own(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options.iter().map(|(id, name)| ((*id).to_string(), (*name).to_string())).collect()
}

// ---- Dicter ----

fn dictate(s: &Ui, l: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mode = |m: RecordMode| move |s: &mut Ui, _: &mut Tx| { s.save(|x| x.record_mode = m); };
    let now = s.s.record_mode;
    let mut start = vec![
        if cfg!(target_os = "macos") { shortcut(s, l, Hotkey::Dictate, "Raccourci", "", &s.s.hotkey_dictate) } else { shortcut(s, l, Hotkey::Record, "Raccourci", "", &s.s.hotkey) },
        ways(
            "mode",
            "Façon de dicter",
            vec![
                way(l, "manual", now == RecordMode::Manual, "Deux appuis", "Un pour commencer, un pour écrire.", mode(RecordMode::Manual)),
                way(l, "ptt", now == RecordMode::PushToTalk, "Touche maintenue", "Tu parles tant que tu tiens le raccourci.", mode(RecordMode::PushToTalk)),
                way(l, "vad", now == RecordMode::Vad, "Arrêt automatique", "Un appui, et ça s'écrit quand tu te tais.", mode(RecordMode::Vad)),
            ],
        ),
    ];
    if now == RecordMode::Vad {
        let silence = s.s.silence_duration_ms as f32 / 1000.0;
        // Le curseur va à l'inverse du seuil enregistré : à droite, une voix
        // plus faible suffit.
        let sensitivity = (55.0 - s.s.vad_threshold * 1000.0).round();
        let shown = format!("{silence:.1}").replace('.', ",");
        start.push(setting(
            l,
            "Silence avant d'écrire",
            &format!("{shown} secondes"),
            slider(l, Range { key: "silence", label: "Silence avant d'écrire", value: silence, min: 0.5, max: 5.0, step: 0.1, shown: format!("{shown} s") }, |x, v| {
                x.silence_duration_ms = (v * 10.0).round() as u32 * 100;
            }),
        ));
        start.push(setting(
            l,
            "Sensibilité",
            "Vers la droite, une voix plus basse est entendue.",
            slider(l, Range { key: "sensitivity", label: "Sensibilité", value: sensitivity, min: 5.0, max: 50.0, step: 1.0, shown: format!("{sensitivity:.0}") }, |x, v| {
                x.vad_threshold = (55.0 - v.round()) / 1000.0;
            }),
        ));
    }
    let langs = [("auto", "Détecter la langue"), ("fr", "Français"), ("en", "Anglais"), ("es", "Espagnol"), ("de", "Allemand"), ("it", "Italien"), ("pt", "Portugais")];
    let language = select(&l.k, s, Choice { key: "language", label: "Langue", current: &s.s.language, options: own(&langs), width: 200.0 }, layer, |s, id, _| {
        s.save(|x| x.language = id.into());
    });
    let max = [("60", "1 minute"), ("120", "2 minutes"), ("300", "5 minutes"), ("600", "10 minutes"), ("0", "Aucune limite")];
    let limit = s.s.max_recording_s.to_string();
    let limit = select(&l.k, s, Choice { key: "limit", label: "Durée maximale", current: &limit, options: own(&max), width: 200.0 }, layer, |s, id, _| {
        s.save(|x| x.max_recording_s = id.parse().unwrap_or(0));
    });
    vec![
        group(l, "start", "Commencer et finir", start),
        group(
            l,
            "speech",
            "Langue et durée",
            vec![
                setting(l, "Langue", "Fixer ta langue va plus vite que la détecter.", language),
                setting(l, "Durée maximale", "Au-delà, ce que tu as dit est écrit.", limit),
            ],
        ),
        col()
            .key("others")
            .w_full()
            .gap(10.0)
            .child(group(
                l,
                "keys",
                "Autres raccourcis",
                vec![
                    setting(l, "Jeter la dictée en cours", "Rien n'est écrit. Échap n'est pris que pendant que tu parles.", caps(l, "escape")),
                    shortcut(s, l, Hotkey::Session, "Démarrer ou arrêter une session", "Pour transcrire longtemps, sans rien taper dans tes apps.", &s.s.hotkey_session),
                    shortcut(s, l, Hotkey::Pause, "Suspendre Flash STT", "Libère la mémoire du modèle. Le même raccourci le réveille.", &s.s.hotkey_pause),
                ],
            ))
            .child(note(l, "note", "Un raccourci ne répond plus ? Une autre app l'utilise sans doute : choisis-en un autre.")),
    ]
}

fn caps(l: &Look, combo: &str) -> El {
    keycaps(combo, l.t.ink, l.t.line, l.t.raised)
}

fn shortcut(s: &Ui, l: &Look, which: Hotkey, label: &str, desc: &str, combo: &str) -> El {
    let t = &l.t;
    let control = if s.capture == Some(which) {
        row()
            .key("capture")
            .label("Appuie sur le nouveau raccourci, Échap pour annuler")
            .role("textbox")
            .focusable(true)
            .h(34.0)
            .px(14.0)
            .center()
            .radius(8.0)
            .border(1.5, t.accent)
            .on_key_preview(|s: &mut Ui, ev: &KeyEvent, _: &mut Tx| {
                s.capture_key(ev);
                true
            })
            .child(text("Appuie sur les touches…").font(theme::label()).color(t.accent))
    } else {
        row().key("combo").h(34.0).gap(12.0).center_y().child(caps(l, combo)).child(button(&l.k, "change", "Changer", ButtonVariant::Neutral, move |s, tx| {
            s.begin_capture(which);
            tx.focus("capture", false);
        }))
    };
    setting(l, label, desc, control)
}

// ---- Texte ----

fn insertion(s: &Ui, l: &Look) -> Vec<El> {
    let m = s.s.insertion_mode;
    let pick = |m: InsertionMode| move |s: &mut Ui, _: &mut Tx| { s.save(|x| x.insertion_mode = m); };
    let paste = if cfg!(target_os = "macos") { "Cmd+V" } else { "Ctrl+V" };
    let mut arrive = vec![ways(
        "how",
        "Comment le texte arrive dans ton app",
        vec![
            way(l, "paste", m == InsertionMode::ClipboardPaste, "Collé d'un coup", &format!("Copié puis collé ({paste}). Le plus rapide, même pour un long texte."), pick(InsertionMode::ClipboardPaste)),
            way(l, "direct", m == InsertionMode::Direct, "Tapé lettre par lettre", "Ton presse-papier n'est jamais touché.", pick(InsertionMode::Direct)),
            way(l, "copy", m == InsertionMode::ClipboardOnly, "Copié seulement", "Tu le colles toi-même, où tu veux.", pick(InsertionMode::ClipboardOnly)),
        ],
    )];
    if m == InsertionMode::ClipboardPaste {
        let label = "Remettre ce que tu avais copié";
        arrive.push(setting(
            l,
            label,
            "Après le collage, ton presse-papier retrouve son ancien contenu.",
            switch(l, "restore", label, s.s.restore_clipboard, |s| { s.save(|x| x.restore_clipboard = !x.restore_clipboard); }),
        ));
    }
    let delay = s.s.insert_delay_ms as f32;
    arrive.push(setting(
        l,
        "Attente avant d'écrire",
        &format!("{delay:.0} ms. Augmente si le début du texte se perd."),
        slider(l, Range { key: "delay", label: "Attente avant d'écrire", value: delay, min: 0.0, max: 500.0, step: 20.0, shown: format!("{delay:.0} ms") }, |x, v| {
            x.insert_delay_ms = v.round() as u32;
        }),
    ));
    let mut all = vec![group(l, "arrive", "Comment le texte arrive dans ton app", arrive)];
    if !cfg!(target_os = "macos") {
        all.push(orders(s, l, "Dis seulement « Ouvre Spotify » : l'app s'ouvre dès que tu te tais, rien n'est écrit."));
    }
    all
}

/// Les phrases toutes faites, reconnues en pleine dictée.
fn orders(s: &Ui, l: &Look, about: &str) -> El {
    let name = "Ordres courts";
    group(
        l,
        "orders",
        "Commandes à la voix",
        vec![setting(l, name, about, switch(l, "orders", name, s.s.voice_commands, |s| { s.save(|x| x.voice_commands = !x.voice_commands); }))],
    )
}

// ---- Piloter ----

#[cfg(target_os = "macos")]
fn pilot(s: &Ui, l: &Look) -> Vec<El> {
    use crate::pilot::{bridge, local};
    let now = s.s.pilot_brain.as_str();
    let pick = |id: &'static str| move |s: &mut Ui, _: &mut Tx| { s.save(|x| x.pilot_brain = id.into()); };
    let mut head = vec![ways(
        "brain",
        "Qui réfléchit",
        vec![
            way(l, "local", !matches!(now, "claude" | "codex" | "opencode"), "Un modèle sur ton Mac", "Ton écran ne quitte pas ton Mac.", pick("local")),
            way(l, "claude", now == "claude", "Claude Code", "Le texte à l'écran part chez le fournisseur de ton agent.", pick("claude")),
            way(l, "codex", now == "codex", "Codex", "Le texte à l'écran part chez OpenAI. Compte dans l'usage de ton abonnement ChatGPT.", pick("codex")),
            way(l, "opencode", now == "opencode", "OpenCode", "Le texte à l'écran part chez le fournisseur choisi dans OpenCode.", pick("opencode")),
        ],
    )];
    if !matches!(now, "claude" | "codex" | "opencode") {
        let ready = s.ctl.as_ref().is_some_and(|c| local::model(&c.paths.models()).is_some());
        if let Some(d) = s.downloads.get(local::FILE) {
            head.push(super::models::progress(l, d, local::FILE).py(12.0));
        } else if ready {
            head.push(setting(l, "Modèle de pilotage", "Prêt.", glyph(&icons::CHECK, 18.0, l.t.accent)));
        } else {
            head.push(setting(
                l,
                "Modèle de pilotage",
                "Qwen 3.5, 2,7 Go. Il lui faut aussi llama.cpp (brew install llama.cpp).",
                button(&l.k, "get", "Télécharger", ButtonVariant::Neutral, |s, _| s.download(local::REPO.into(), local::FILE.into())),
            ));
        }
    }
    let door = "Laisser un agent piloter";
    let mut outside = vec![setting(
        l,
        door,
        "Un agent déjà ouvert peut voir la fenêtre devant et agir. Envoyer, payer ou supprimer attend toujours ton accord.",
        switch(l, "door", door, s.s.pilot_door, |s| { s.save(|x| x.pilot_door = !x.pilot_door); }),
    )];
    if s.s.pilot_door {
        let copy = |key: &'static str, agent: &'static str| {
            button(&l.k, key, "Copier la commande", ButtonVariant::Neutral, move |s, _| {
                let r = crate::clipboard::copy(&bridge::command_for(agent));
                if s.try_or_say(r).is_some() {
                    s.say("Commande copiée");
                }
            })
        };
        outside.push(setting(l, "Brancher Claude Code", "Colle cette commande dans ton terminal.", copy("copy-claude", "claude")));
        outside.push(setting(l, "Brancher Codex", "Pareil. Pour un autre agent, le serveur MCP est « flash-stt mcp ».", copy("copy-codex", "codex")));
    }
    vec![
        group(
            l,
            "ask",
            "Demander quelque chose",
            vec![shortcut(s, l, Hotkey::Record, "Raccourci", "Appuie une fois, puis parle : il écoute et enchaîne. « C'est d'accord » accepte, « stop » arrête, « c'est tout » termine.", &s.s.hotkey)],
        ),
        group(l, "head", "Qui réfléchit", head),
        orders(s, l, "« Ouvre Notes et écris bonjour », « Clique sur Répondre », « Baisse le son » : reconnus aussi en pleine dictée, sans modèle."),
        group(l, "outside", "Agents", outside),
    ]
}

// ---- Micro et sons ----

fn audio(s: &Ui, l: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let t = &l.t;
    let mut options = vec![(String::new(), "Celui du système".to_string())];
    options.extend(s.devices.iter().map(|d| (d.clone(), d.clone())));
    if !options.iter().any(|o| o.0 == s.s.audio_device) {
        options.push((s.s.audio_device.clone(), format!("{} (débranché)", s.s.audio_device)));
    }
    let device = select(
        &l.k,
        s,
        Choice { key: "device", label: "Micro", current: &s.s.audio_device, options, width: 240.0 },
        layer,
        |s, id, _| {
            s.leave_mic_test();
            s.save(|x| x.audio_device = id.into());
        },
    );
    let test = col()
        .w_full()
        .px(l.t.inset)
        .py(14.0)
        .gap(12.0)
        .child(
            row()
                .key("row")
                .w_full()
                .center_y()
                .gap(24.0)
                .child(
                    col()
                        .key("about")
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text("Essayer").key("a").font(theme::label()).color(t.ink))
                        .child(text("Parle : la barre doit bouger.").key("b").font(theme::small()).color(t.muted)),
                )
                .child(button(&l.k, "probe", if s.probing { "Arrêter" } else { "Tester le micro" }, ButtonVariant::Neutral, |s, _| s.toggle_mic_test())),
        )
        .child(
            el().key("meter").w_full().h(6.0).radius(3.0).fill(t.ink.alpha(0.14)).child(
                el().key("fill")
                    .w_full()
                    .h_full()
                    .radius(3.0)
                    .fill(t.accent)
                    .origin(0.0, 0.5)
                    .live_w_frac(s.probe.level.smooth(rune::Spring::new(0.12, 0.0))),
            ),
        );
    let volume = s.s.sound_volume as f32;
    let label = "Signaux sonores";
    let mut signals = vec![setting(
        l,
        label,
        "Quand tu commences, quand tu finis et quand le texte est prêt.",
        switch(l, "on", label, s.s.sounds_enabled, |s| { s.save(|x| x.sounds_enabled = !x.sounds_enabled); }),
    )];
    // Coupés, ils ne se jouent pas non plus à l'essai.
    if s.s.sounds_enabled {
        signals.push(setting(
            l,
            "Volume",
            &format!("{volume:.0} %"),
            slider(l, Range { key: "volume", label: "Volume", value: volume, min: 0.0, max: 100.0, step: 5.0, shown: format!("{volume:.0} %") }, |x, v| x.sound_volume = v.round() as u32),
        ));
        let all = [
            ("Début", SoundKind::Start),
            ("Fin", SoundKind::Stop),
            ("Texte prêt", SoundKind::Done),
            ("Refus", SoundKind::Reject),
            ("Pause", SoundKind::Pause),
            ("Reprise", SoundKind::Resume),
        ];
        signals.push(
            col()
                .w_full()
                .px(l.t.inset)
                .py(14.0)
                .gap(10.0)
                .child(text("Écouter chaque signal").key("label").font(theme::label()).color(l.t.ink))
                .child(row().key("all").w_full().gap(6.0).flex_wrap().children(all.map(|(name, kind)| button(&l.k, name, name, ButtonVariant::Neutral, move |_, _| crate::sounds::play(kind))))),
        );
    }
    vec![group(l, "input", "Micro", vec![setting(l, "Micro utilisé", "", device), test]), group(l, "sounds", "Sons", signals)]
}

// ---- Apparence ----

fn look(s: &Ui, l: &Look) -> Vec<El> {
    let themes = ["system", "light", "dark"];
    let theme_now = themes.iter().position(|t| *t == s.s.theme);
    let meters = ["wave", "bar"];
    let meter_now = meters.iter().position(|m| *m == s.s.meter_style);
    let accents = row().key("accents").role("radiogroup").label("Couleur").focus_group().gap(10.0).children(ACCENTS.map(|(id, name, _, _)| {
        let on = s.s.accent == id;
        let c = theme::accent(id, l.t.dark);
        row()
            .key(id.to_string())
            .role("radio")
            .label(name)
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .size(30.0, 30.0)
            .center()
            .radius(15.0)
            .border(2.0, if on { c } else { c.alpha(0.0) })
            .cursor(Cursor::Pointer)
            .focus_ring(2.0, 2.0, l.t.ink)
            .help(name)
            .on_press(move |s: &mut Ui| { s.save(|x| x.accent = id.into()); })
            .child(el().key("dot").size(20.0, 20.0).radius(10.0).fill(c))
    }));
    let ink = ACCENTS.iter().find(|a| a.0 == s.s.accent).unwrap_or(&ACCENTS[0]).1;
    let preview = "Aperçu du texte";
    vec![
        col()
            .key("style")
            .w_full()
            .gap(8.0)
            .child(super::kit::part(&l.t, "Style de l'app").key("group").px(super::kit::aside(&l.t)))
            .child(looks::picker(s, l)),
        group(
            l,
            "colors",
            "Thème et couleur",
            vec![
                setting(
                    l,
                    "Thème",
                    "",
                    SegmentedControl::new(&["Système", "Clair", "Sombre"], theme_now)
                        .label("Thème")
                        .on_pick(move |s: &mut Ui, i: usize, _: &mut Tx| { s.save(|x| x.theme = themes[i].into()); })
                        .build(&l.k)
                        .key("theme"),
                ),
                setting(l, "Couleur", &format!("{ink}, pour ta voix{}", if l.t.gutter > 0.0 { " et les curseurs." } else { ", les boutons et les curseurs." }), accents),
            ],
        ),
        group(
            l,
            "overlay",
            "Pendant que tu parles",
            vec![
                setting(l, "Place de la bande", "Elle s'affiche par-dessus tes apps, sans prendre le clavier.", positions(l, "overlay-position", "Place de la bande", &s.s.overlay_position, |x, p| x.overlay_position = p.into())),
                setting(
                    l,
                    "Niveau de ta voix",
                    "Un tracé qui suit ta voix, ou une simple barre.",
                    SegmentedControl::new(&["Tracé", "Barre"], meter_now)
                        .label("Niveau de ta voix")
                        .on_pick(move |s: &mut Ui, i: usize, _: &mut Tx| { s.save(|x| x.meter_style = meters[i].into()); })
                        .build(&l.k)
                        .key("meter-style"),
                ),
                setting(
                    l,
                    preview,
                    "Approximatif avec Whisper. Nemotron l'affiche toujours.",
                    switch(l, "preview", preview, s.s.partial_preview, |s| { s.save(|x| x.partial_preview = !x.partial_preview); }),
                ),
                setting(l, "Place du chrono de session", "Il reste visible tant qu'une session tourne.", positions(l, "pill-position", "Place du chrono de session", &s.s.session_pill_position, |x, p| x.session_pill_position = p.into())),
            ],
        ),
    ]
}

/// Un petit écran : on clique là où la bande doit apparaître.
fn positions(l: &Look, key: &'static str, label: &str, now: &str, set: fn(&mut crate::settings::Settings, &str)) -> El {
    let t = &l.t;
    col()
        .key(key)
        .role("radiogroup")
        .label(label)
        .focus_group()
        .size(132.0, 72.0)
        .px(4.0).py(4.0)
        .justify_between()
        .radius(8.0)
        .fill(t.raised)
        .border(1.0, t.line)
        .children(POSITIONS.map(|line| {
            row().key(line[0].0).w_full().justify_between().children(line.map(|(id, name)| {
                let on = now == id;
                row()
                    .key(id.to_string())
                    .role("radio")
                    .label(name)
                    .checked(on)
                    .focusable(true)
                    .focus_selected(on)
                    .size(40.0, 26.0)
                    .center()
                    .radius(6.0)
                    .cursor(Cursor::Pointer)
                    .hover(t.hover)
                    .focus_ring(2.0, 0.0, t.accent)
                    .on_press(move |s: &mut Ui| { s.save(|x| set(x, id)); })
                    .child(el().key("mark").size(24.0, 7.0).radius(3.5).fill(if on { t.accent } else { t.muted.alpha(0.5) }))
            }))
        }))
}

// ---- Système ----

fn system(s: &Ui, l: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let unload = s.s.auto_unload_minutes.to_string();
    let unload = select(
        &l.k,
        s,
        Choice {
            key: "unload",
            label: "Libérer la mémoire",
            current: &unload,
            options: own(&[("0", "Jamais"), ("1", "Après 1 minute"), ("5", "Après 5 minutes"), ("10", "Après 10 minutes"), ("30", "Après 30 minutes")]),
            width: 200.0,
        },
        layer,
        |s, id, _| { s.save(|x| x.auto_unload_minutes = id.parse().unwrap_or(5)); },
    );
    let mut engines = vec![("auto", "Automatique"), ("cpu", "Processeur seul")];
    if cfg!(windows) {
        engines.push(("cuda", "Carte NVIDIA (CUDA)"));
    } else if s.s.engine_backend == "cuda" {
        engines[0].0 = "cuda";
    }
    let engine = select(&l.k, s, Choice { key: "engine", label: "Calcul", current: &s.s.engine_backend, options: own(&engines), width: 200.0 }, layer, |s, id, _| {
        s.save(|x| x.engine_backend = id.into());
    });
    let tray = if cfg!(target_os = "macos") { "la barre des menus" } else { "la zone de notification" };
    let auto = "Ouvrir au démarrage";
    let mut start = vec![setting(l, auto, "Flash STT est prêt dès que tu ouvres ta session.", switch(l, "autostart", auto, s.autostart, |s| s.toggle_autostart()))];
    if s.autostart {
        let quiet = "Démarrer sans fenêtre";
        start.push(setting(l, quiet, &format!("Au démarrage, il attend dans {tray}."), switch(l, "minimized", quiet, s.s.start_minimized, |s| { s.save(|x| x.start_minimized = !x.start_minimized); })));
    }
    let keep = "Rester actif quand tu fermes la fenêtre";
    start.push(setting(l, keep, &format!("Il continue dans {tray}, tes raccourcis marchent toujours."), switch(l, "tray", keep, s.s.close_to_tray, |s| { s.save(|x| x.close_to_tray = !x.close_to_tray); })));
    vec![
        group(l, "start", "Démarrage et fenêtre", start),
        group(
            l,
            "engine",
            "Calcul et mémoire",
            vec![
                setting(l, "Calcul", "Automatique prend la carte graphique si elle convient.", engine),
                setting(l, "Libérer la mémoire", "Le modèle se décharge s'il ne sert pas, et revient à la dictée suivante.", unload),
            ],
        ),
    ]
}

// ---- Aide et données ----

fn help(s: &Ui, l: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let level = select(
        &l.k,
        s,
        Choice { key: "log-level", label: "Détail du journal", current: &s.s.log_level, options: own(&[("off", "Éteint"), ("warn", "Problèmes"), ("info", "Normal"), ("debug", "Tout")]), width: 160.0 },
        layer,
        |s, id, _| { s.save(|x| x.log_level = id.into()); },
    );
    let intro = setting(l, "Revoir l'introduction", "L'apparence, le micro, le raccourci et un premier essai.", button(&l.k, "welcome", "Revoir", ButtonVariant::Neutral, |s, _| s.open_welcome()));
    let mut data = vec![setting(
        l,
        "Dossier de Flash STT",
        &format!("Tout est transcrit et gardé sur {MACHINE}."),
        button(&l.k, "data", "Ouvrir le dossier", ButtonVariant::Neutral, |s, tx| s.open_folder(|c| c.paths.root.clone(), tx)),
    )];
    data.extend(collect(s, l));
    vec![
        group(l, "help", "Aide", vec![intro]),
        group(l, "data", "Tes données", data),
        group(l, "journal", "Si quelque chose ne marche pas", journal(s, l, level)),
        group(l, "wipe", "Effacer ou réinitialiser", wipe(s, l)),
        note(l, "about", &format!("Flash STT {}. Interface Rune, moteur transcribe.cpp.", env!("CARGO_PKG_VERSION"))),
    ]
}

/// Ce qui ne se rattrape pas, en dernier et à part.
fn wipe(s: &Ui, l: &Look) -> Vec<El> {
    let mut rows = Vec::new();
    if s.collect.count > 0 {
        rows.push(setting(
            l,
            "Supprimer les enregistrements",
            &format!("{}, audio et texte. Tes dictées restent dans l'historique.", recordings(s.collect.count as usize)),
            button(&l.k, "clear", "Supprimer", ButtonVariant::Danger, |s, _| s.confirm = Some(Confirm::ClearCollect)),
        ));
    }
    rows.push(setting(l, "Tout remettre comme au départ", "Tes modèles et ton historique sont gardés.", button(&l.k, "reset", "Réinitialiser", ButtonVariant::Danger, |s, _| s.confirm = Some(Confirm::Reset))));
    rows
}

fn recordings(n: usize) -> String {
    format!("{n} enregistrement{}", if n > 1 { "s" } else { "" })
}

fn collect(s: &Ui, l: &Look) -> Vec<El> {
    let label = "Aider à améliorer les modèles";
    let desc = format!("Garde sur {MACHINE} l'audio et le texte de tes dictées, pour entraîner des modèles qui comprennent mieux notre accent. Rien n'est envoyé : tu exportes un zip et tu le donnes toi-même.");
    let mut rows = vec![setting(l, label, &desc, switch(l, "collect", label, s.s.data_collection, |s| {
        s.save(|x| {
            x.data_collection = !x.data_collection;
            if x.data_collection && x.collect_contributor.is_empty() {
                x.collect_contributor = crate::collect::new_contributor_id();
            }
        });
    }))];
    if s.s.data_collection || s.collect.count > 0 {
        let c = &s.collect;
        let minutes = (c.seconds / 60.0).round();
        let title = recordings(c.count as usize);
        let mut detail = format!("{minutes:.0} min, {}", bytes(c.bytes));
        if !s.s.collect_contributor.is_empty() {
            detail += &format!(", identifiant anonyme {}", s.s.collect_contributor);
        }
        let export = if c.count > 0 {
            button(&l.k, "export", if s.exporting { "Export…" } else { "Exporter" }, ButtonVariant::Neutral, |s, tx| s.export_collect(tx))
        } else {
            row().key("export")
        };
        rows.push(setting(l, &title, &detail, export));
    }
    rows
}

fn journal(s: &Ui, l: &Look, level: El) -> Vec<El> {
    let t = &l.t;
    let mut rows = vec![setting(l, "Journal", "Ce que Flash STT note en travaillant.", level)];
    if s.s.log_level != "off" {
        let lines = if s.logs.is_empty() { "Rien pour l'instant.".to_string() } else { s.logs.join("\n") };
        rows.push(
            col()
                .w_full()
                .px(l.t.inset)
                .py(14.0)
                .gap(10.0)
                .child(
                    col().key("lines").w_full().max_h(160.0).px(12.0).py(12.0).radius(t.round).fill(t.raised).scroll(ScrollSpec::stick_bottom()).child(
                        text(lines).key("text").font(rune::TextStyle::new(11.5, 400.0).lh(17.0).mono()).color(t.muted).wrap_anywhere().selectable(true),
                    ),
                )
                .child(row().key("do").child(button(&l.k, "logs", "Ouvrir le dossier du journal", ButtonVariant::Neutral, |s, tx| {
                    s.open_folder(|c| c.paths.log().parent().map_or(c.paths.root.clone(), std::path::Path::to_path_buf), tx);
                }))),
        );
    }
    rows
}

impl Ui {
    fn toggle_autostart(&mut self) {
        let Some(h) = self.host.clone() else { return };
        let r = h.set_autostart(!self.autostart);
        self.try_or_say(r);
        self.autostart = h.autostart();
    }

    pub fn start_with_system(&mut self) {
        if !self.autostart {
            self.toggle_autostart();
        }
    }

    fn open_folder(&mut self, dir: fn(&crate::controller::Controller) -> std::path::PathBuf, tx: &mut Tx) {
        let Some(c) = self.ctl.clone() else { return };
        let r = tx.open_path(dir(&c)).map_err(|e| e.to_string());
        self.try_or_say(r);
    }

    fn export_collect(&mut self, tx: &mut Tx) {
        if self.exporting {
            return;
        }
        let mut o = FileDialogOptions::new().filter("Archive zip", &["zip"]);
        o.title = "Exporter les enregistrements".into();
        o.file_name = Some(format!("flash-stt-{}.zip", self.s.collect_contributor));
        tx.save_file::<Ui>(o, |s, r, _| match r {
            Ok(Some(dest)) => {
                if let Some(c) = &s.ctl {
                    s.exporting = true;
                    c.collect_export(dest);
                }
            }
            Ok(None) => {}
            Err(e) => s.say_bad(e.to_string()),
        });
    }
}
