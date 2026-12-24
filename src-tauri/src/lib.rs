//! Flash STT v3 — assembly Tauri : plugins, moteur, hotkey, commands.

mod audio;
mod postprocess;
mod diarize;
mod session;
mod session_audio;
mod clipboard;
mod collect;
mod commands;
mod engine;
mod history;
mod insert;
mod logging;
mod models;
mod settings;
mod sounds;
mod state;
mod transcriber;
mod ui_locks;
mod vad;

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use commands::ManagedState;
use engine::{DictationEngine, EngineEvent, Emitter as EngineEmitter, TranscriberFactory};
use settings::Settings;
use state::{StateMachine, SystemState};
use transcriber::Transcriber;

/// Argument ajouté au lancement par Windows (démarrage automatique) : seul
/// ce lancement-là peut rester réduit, un lancement manuel ouvre la fenêtre.
const AUTOSTART_ARG: &str = "--autostart";

/// Ouvre la fenêtre principale au premier plan.
pub(crate) fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Dictée ou session refusée faute de modèle : ouvre l'app sur la page
/// Modèles (l'overlay est caché hors dictée, un message n'y serait pas vu).
pub(crate) fn ask_model_download(app: &tauri::AppHandle, model: &str) {
    log::warn!("modèle non téléchargé ({model}) : ouverture de la page Modèles");
    show_main(app);
    let _ = app.emit("model-missing", model);
}

fn app_data_dir(app: &tauri::AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from(".").join("data"))
}

/// Icône du tray selon l'état : enregistrement (point rouge), pause (gris),
/// sinon normale.
fn tray_image(s: SystemState) -> Option<tauri::image::Image<'static>> {
    let bytes: &'static [u8] = match s {
        SystemState::Recording | SystemState::Session => include_bytes!("../icons/tray-rec.png"),
        SystemState::Paused => include_bytes!("../icons/tray-pause.png"),
        _ => include_bytes!("../icons/tray-normal.png"),
    };
    tauri::image::Image::from_bytes(bytes).ok()
}

fn set_tray_state(app: &tauri::AppHandle, s: SystemState) {
    if let (Some(tray), Some(img)) = (app.tray_by_id("main"), tray_image(s)) {
        let _ = tray.set_icon(Some(img));
    }
}

/// Tailles logiques de la fenêtre overlay : panneau de dictée, pastille de session.
const OVERLAY_SIZE: (f64, f64) = (340.0, 96.0);
const PILL_SIZE: (f64, f64) = (112.0, 34.0);

/// Overlay transparent aux clics (session : la pastille reste affichée
/// longtemps, elle ne doit jamais bloquer la souris).
fn set_overlay_click_through(app: &tauri::AppHandle, on: bool) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.set_ignore_cursor_events(on);
    }
}

fn show_overlay(app: &tauri::AppHandle) {
    let position = app
        .state::<ManagedState>()
        .settings
        .read()
        .unwrap()
        .overlay_position
        .clone();
    position_overlay(app, &position);
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.show();
    }
}

/// Place l'overlay selon la position choisie (marges 20px, 80px en bas).
fn position_overlay(app: &tauri::AppHandle, position: &str) {
    if let Some(w) = app.get_webview_window("overlay") {
        // La même fenêtre sert aussi de pastille : on lui rend sa taille.
        let _ = w.set_size(tauri::LogicalSize::new(OVERLAY_SIZE.0, OVERLAY_SIZE.1));
        if let Ok(Some(m)) = w.current_monitor() {
            let mw = m.size().width as f64;
            let mh = m.size().height as f64;
            let (ww, wh) = (340.0, 96.0);
            let margin = 20.0;
            let x = match position {
                "top-left" | "bottom-left" => margin,
                "top-right" | "bottom-right" => mw - ww - margin,
                _ => (mw - ww) / 2.0, // centre
            };
            let y = if position.starts_with("top") {
                margin
            } else {
                mh - wh - 80.0
            };
            let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
        }
    }
}

/// Pastille de session : fenêtre réduite à la pastille, transparente aux
/// clics, collée au bord de la zone de travail (au-dessus de la barre des
/// tâches) à la position choisie.
fn show_session_pill(app: &tauri::AppHandle) {
    let position = app
        .state::<ManagedState>()
        .settings
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .session_pill_position
        .clone();
    place_session_pill(app, &position);
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.show();
    }
}

pub(crate) fn place_session_pill(app: &tauri::AppHandle, position: &str) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    let _ = w.set_ignore_cursor_events(true);
    let _ = w.set_size(tauri::LogicalSize::new(PILL_SIZE.0, PILL_SIZE.1));
    if let Ok(Some(m)) = w.current_monitor() {
        let sf = m.scale_factor();
        let wa = m.work_area();
        let (ax, ay) = (f64::from(wa.position.x), f64::from(wa.position.y));
        let (aw, ah) = (f64::from(wa.size.width), f64::from(wa.size.height));
        let (pw, ph) = (PILL_SIZE.0 * sf, PILL_SIZE.1 * sf);
        let edge = 12.0 * sf;
        let x = if position.ends_with("left") {
            ax + edge
        } else if position.ends_with("right") {
            ax + aw - pw - edge
        } else {
            ax + (aw - pw) / 2.0
        };
        let y = if position.starts_with("top") { ay + edge } else { ay + ah - ph - edge };
        let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }
    // Dans les coins, la pastille se colle au bord de sa fenêtre.
    let align = if position.ends_with("left") {
        "left"
    } else if position.ends_with("right") {
        "right"
    } else {
        "center"
    };
    let _ = app.emit_to("overlay", "pill-align", align);
}

fn hide_overlay(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    // Ce callback tourne sur le MAIN THREAD Tauri : toute action
                    // longue (stop -> inférence) DOIT partir dans un thread,
                    // sinon la fenêtre passe en "Not Responding".
                    let state = app.state::<ManagedState>();
                    let hotkey = state.engine.settings_hotkey();
                    let pause_key = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).hotkey_pause.clone();
                    let is_record = Shortcut::from_str(&hotkey)
                        .map(|w| shortcut == &w)
                        .unwrap_or(false);
                    let is_pause = Shortcut::from_str(&pause_key)
                        .map(|w| shortcut == &w)
                        .unwrap_or(false);
                    let session_key = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).hotkey_session.clone();
                    let is_session = Shortcut::from_str(&session_key)
                        .map(|w| shortcut == &w)
                        .unwrap_or(false);
                    if event.state() != ShortcutState::Pressed {
                        // PTT : le relâchement n'intéresse que la hotkey d'enregistrement
                        if is_record
                            && !state.engine.is_paused()
                            && state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).record_mode
                                == crate::settings::RecordMode::PushToTalk
                            && state.engine.state() == SystemState::Recording
                        {
                            let engine = Arc::clone(&state.engine);
                            std::thread::spawn(move || {
                                let _ = engine.request_stop();
                            });
                        }
                        return;
                    }
                    // Échap pendant l'enregistrement : annule (jette sans transcrire).
                    // Le shortcut n'est enregistré que pendant l'enregistrement.
                    let is_escape = tauri_plugin_global_shortcut::Shortcut::from_str("escape")
                        .map(|s| shortcut == &s)
                        .unwrap_or(false);
                    if is_escape {
                        if state.engine.state() == SystemState::Recording {
                            let engine = Arc::clone(&state.engine);
                            std::thread::spawn(move || {
                                let _ = engine.request_cancel();
                            });
                        }
                        return;
                    }
                    if is_session {
                        let app2 = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = commands::session_toggle_impl(&app2) {
                                log::warn!("session : {e}");
                            }
                        });
                        return;
                    }
                    if is_pause {
                        let paused = state.engine.is_paused();
                        let app2 = app.clone();
                        std::thread::spawn(move || {
                            let _ = if paused {
                                commands::resume_system(app2)
                            } else {
                                commands::pause_system(app2)
                            };
                        });
                        return;
                    }
                    if is_record && state.engine.is_paused() {
                        // Dictée tentée pendant la pause : son de refus +
                        // overlay « En pause » 2,5 s avec la touche de réactivation.
                        crate::sounds::play(crate::sounds::SoundKind::Reject);
                        let _ = app.emit_to("overlay", "state-changed", "Paused");
                        let _ = app.emit_to("overlay", "error", format!("Réactiver : {}", pause_key.to_uppercase()));
                        show_overlay(app);
                        let app2 = app.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(2500));
                            if app2.state::<ManagedState>().engine.is_paused() {
                                hide_overlay(&app2);
                            }
                        });
                        return;
                    }
                    if is_record && !state.engine.is_paused() {
                        let mode = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).record_mode;
                        let recording = state.engine.state() == SystemState::Recording;
                        let engine = Arc::clone(&state.engine);
                        let app2 = app.clone();
                        std::thread::spawn(move || {
                            let started = if mode == crate::settings::RecordMode::PushToTalk {
                                engine.request_start().is_ok()
                            } else if recording {
                                let _ = engine.request_stop();
                                false
                            } else {
                                engine.request_start().is_ok()
                            };
                            // Échap annule l'enregistrement : à capter à CHAQUE
                            // démarrage (la hotkey globale ne passe pas par la
                            // command start_recording).
                            if started {
                                use std::str::FromStr;
                                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                                if let Ok(sc) = tauri_plugin_global_shortcut::Shortcut::from_str("escape") {
                                    let _ = app2.global_shortcut().register(sc);
                                }
                            }
                        });
                    }
                })
                .build(),
        )
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let hide = window
                        .app_handle()
                        .state::<ManagedState>()
                        .settings
                        .read()
                        .unwrap()
                        .close_to_tray;
                    if hide {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .setup(|app| {
            use tauri_plugin_global_shortcut::GlobalShortcutExt;

            let handle = app.handle().clone();
            let data_dir = app_data_dir(&handle);
            std::fs::create_dir_all(&data_dir).ok();
            let settings_path = data_dir.join("settings.json");
            let settings = Arc::new(RwLock::new(Settings::load(&settings_path)));
            let log_path = data_dir.join("logs").join("flashstt.log");
            crate::logging::init(
                &log_path,
                match settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).log_level.as_str() {
                    "off" => log::LevelFilter::Off,
                    "error" => log::LevelFilter::Error,
                    "warn" => log::LevelFilter::Warn,
                    "debug" => log::LevelFilter::Debug,
                    _ => log::LevelFilter::Info,
                },
            );
            {
                let s = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
                crate::sounds::configure(s.sounds_enabled, s.sound_volume);
            }

            let model_dir = data_dir.join("models");
            std::fs::create_dir_all(&model_dir).ok();
            crate::diarize::remove_legacy(&model_dir);

            let emitter: EngineEmitter = {
                let h = handle.clone();
                Arc::new(move |ev| match ev {
                    EngineEvent::State(s) => {
                        let _ = h.emit("state-changed", s.as_str());
                        set_tray_state(&h, s);
                        match s {
                            SystemState::Recording | SystemState::Transcribing => {
                                set_overlay_click_through(&h, false);
                                show_overlay(&h);
                            }
                            // Session : pastille « ● chrono » discrète.
                            SystemState::Session => show_session_pill(&h),
                            SystemState::Idle | SystemState::Paused | SystemState::Error => hide_overlay(&h),
                        }
                    }
                    EngineEvent::Level(v) => {
                        let _ = h.emit("audio-level", v);
                    }
                    EngineEvent::Done(t) => {
                        let _ = h.emit("transcription-done", t);
                    }
                    EngineEvent::Error(m) => {
                        let _ = h.emit("error", m);
                    }
                    EngineEvent::Model(name) => {
                        let _ = h.emit("model-status", name);
                    }
                    EngineEvent::Preview(t) => {
                        let _ = h.emit("preview-text", t);
                    }
                    EngineEvent::ModelMissing(model) => ask_model_download(&h, &model),
                })
            };
            let transcriber_factory: TranscriberFactory = {
                let md = model_dir.clone();
                Arc::new(move |s: &Settings| {
                    let path = crate::models::resolve_model(&md, &s.model_name);
                    let backend = s.engine_backend.as_str();
                    let force_cpu = backend == "cpu";
                    let force_cuda = backend == "cuda";
                    // "auto" n'est pas un code ISO : None = autodétection du modèle
                    let lang = (s.language != "auto" && !s.language.is_empty())
                        .then(|| s.language.clone());
                    match crate::transcriber::detect_kind(&path) {
                        crate::transcriber::EngineKind::Nemotron => Ok(Box::new(
                            crate::transcriber::NemotronTranscriber::new(&path)
                                .map_err(|e| e.to_string())?,
                        ) as Box<dyn Transcriber>),
                        // .bin ET .gguf : transcribe.cpp (seul ggml de l'exe, CUDA natif)
                        _ => Ok(Box::new(
                            crate::transcriber::GgufTranscriber::new_bin(
                                &path,
                                force_cpu,
                                force_cuda,
                                lang,
                            )
                            .map_err(|e| e.to_string())?,
                        ) as Box<dyn Transcriber>),
                    }
                })
            };
            let inserter = Arc::new(engine::SendInputInserter::new(settings.clone()));

            let fsm = Arc::new(StateMachine::new(SystemState::Idle));
            let history_store = Arc::new(crate::history::HistoryStore::open(
                &data_dir.join("flashstt.db"),
            )?);
            let engine = DictationEngine::new(
                fsm,
                settings.clone(),
                model_dir.clone(),
                emitter,
                transcriber_factory,
                inserter,
                Some(Arc::clone(&history_store)),
            );

            app.manage(ManagedState {
                engine: engine.clone(),
                settings: settings.clone(),
                settings_path: settings_path.clone(),
                model_dir: model_dir.clone(),
                download_cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                download_pause: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                probe: Mutex::new(None),
                history: history_store,
                log_path: log_path.clone(),
                collect_dir: data_dir.join("collecte"),
            });
            engine.set_collect_dir(data_dir.join("collecte"));

            // Fenêtre principale (créée cachée) : affichée, sauf lancement
            // par Windows avec « Démarrer réduit » (reste dans la zone de
            // notification).
            {
                let by_windows = std::env::args().any(|a| a == AUTOSTART_ARG);
                let start_minimized =
                    settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).start_minimized;
                if by_windows && start_minimized {
                    log::info!("démarrage réduit (lancé par Windows)");
                } else if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                }
                // Démarrage auto activé avant l'ajout de AUTOSTART_ARG : on
                // réécrit l'entrée Windows pour qu'elle porte l'argument.
                use tauri_plugin_autostart::ManagerExt;
                let al = app.autolaunch();
                if al.is_enabled().unwrap_or(false) {
                    if let Err(e) = al.enable() {
                        log::warn!("démarrage auto : mise à jour impossible : {e}");
                    }
                }
            }
            app.manage(Arc::new(session::SessionManager::new(
                Arc::clone(&engine),
                handle.clone(),
                data_dir.join("sessions"),
            )));

            // Tray : icône + menu (Ouvrir / Pause / Modèles / Quitter).
            {
                use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
                use tauri::tray::TrayIconBuilder;

                let managed = app.state::<ManagedState>();
                let open = MenuItem::with_id(app, "open", "Ouvrir", true, None::<&str>)?;
                let sep1 = PredefinedMenuItem::separator(app)?;
                let pause_item = MenuItem::with_id(
                    app,
                    "pause",
                    if managed.engine.is_paused() { "Réactiver le système" } else { "Suspendre le système" },
                    true,
                    None::<&str>,
                )?;
                app.manage(commands::PauseMenuItem(pause_item.clone()));
                let sep2 = PredefinedMenuItem::separator(app)?;
                let models_label = MenuItem::with_id(app, "models-lbl", "Modèle actif", false, None::<&str>)?;
                let mut model_items = Vec::new();
                let active_model = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
                for m in crate::models::catalog() {
                    if crate::models::is_installed(&model_dir, &m.id) {
                        let checked = m.id == active_model;
                        model_items.push(CheckMenuItem::with_id(
                            app,
                            format!("model:{id}", id = m.id),
                            m.id.trim_start_matches("ggml-").trim_end_matches(".bin").to_string(),
                            true,
                            checked,
                            None::<&str>,
                        )?);
                    }
                }
                let sep3 = PredefinedMenuItem::separator(app)?;
                let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;

                let mut items: Vec<&dyn tauri::menu::IsMenuItem<_>> =
                    vec![&open, &sep1, &pause_item, &sep2, &models_label];
                for mi in &model_items {
                    items.push(mi as &dyn tauri::menu::IsMenuItem<_>);
                }
                items.push(&sep3);
                items.push(&quit);
                let menu = Menu::with_items(app, &items)?;

                let initial = if managed.engine.is_paused() { SystemState::Paused } else { SystemState::Idle };
                TrayIconBuilder::with_id("main")
                    .icon(tray_image(initial).or_else(|| app.default_window_icon().cloned()).unwrap())
                    .tooltip("Flash STT")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "open" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "pause" => {
                            let _ = if app.state::<ManagedState>().engine.is_paused() {
                                commands::resume_system(app.clone())
                            } else {
                                commands::pause_system(app.clone())
                            };
                        }
                        "quit" => app.exit(0),
                        id => {
                            if let Some(model_id) = id.strip_prefix("model:") {
                                let state = app.state::<ManagedState>();
                                let _ = commands::set_model(state, model_id.to_string());
                            }
                        }
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let tauri::tray::TrayIconEvent::DoubleClick { .. } = event {
                            if let Some(w) = tray.app_handle().get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }

            let gs = handle.global_shortcut();
            engine.set_app(handle.clone());
            let hk = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).hotkey.clone();
            if let Ok(sc) = Shortcut::from_str(&hk) {
                gs.register(sc).map_err(|e| format!("Hotkey registration failed: {e}"))?;
            }
            let hk_pause = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).hotkey_pause.clone();
            if let Ok(sc) = Shortcut::from_str(&hk_pause) {
                gs.register(sc).map_err(|e| format!("Pause hotkey failed: {e}"))?;
            }
            let hk_session = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).hotkey_session.clone();
            if let Ok(sc) = Shortcut::from_str(&hk_session) {
                // Non bloquant : un raccourci déjà pris ailleurs ne doit pas
                // empêcher l'app de démarrer.
                if let Err(e) = gs.register(sc) {
                    log::warn!("Session hotkey failed: {e}");
                }
            }

            // Warm-start : charge le modèle immédiatement (VRAM si CUDA) au
            // lancement, pas à la première transcription. Non-bloquant.
            // Rien à charger si le modèle n'est pas encore téléchargé.
            let model = settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
            if engine.model_installed(&model) {
                let engine = Arc::clone(&engine);
                std::thread::spawn(move || {
                    if let Err(e) = engine.reload_model() {
                        log::warn!("Warm-start model load: {e}");
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::start_recording,
            commands::stop_recording,
            commands::get_settings,
            commands::save_settings,
            commands::catalog_state,
            commands::download_model,
            commands::cancel_download,
            commands::pause_download,
            commands::set_model,
            commands::unload_model,
            commands::list_audio_devices,
            commands::start_level_probe,
            commands::stop_level_probe,
            commands::play_sound,
            commands::history_list,
            commands::history_delete,
            commands::history_clear,
            commands::history_reinsert,
            commands::history_copy,
            commands::reset_settings,
            commands::system_info,
            commands::get_log_tail,
            commands::set_log_level,
            commands::open_logs_folder,
            commands::pause_system,
            commands::resume_system,
            commands::hf_search,
            commands::hf_files,
            commands::set_window_theme,
            commands::session_toggle,
            commands::session_status,
            commands::open_sessions_folder,
            commands::list_sessions,
            commands::read_session,
            commands::open_session,
            commands::position_overlay,
            commands::position_session_pill,
            commands::diarize_model_info,
            commands::model_ready,
            commands::collect_info,
            commands::set_collect,
            commands::collect_export,
            commands::collect_clear,
            commands::open_collect_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
