//! Commands Tauri — surface exposée au frontend.

use std::sync::{Arc, Mutex, RwLock};
use tauri::{Manager, State};
use crate::engine::DictationEngine;
use crate::settings::Settings;

/// Entrée « Suspendre / Réactiver » du menu du tray : son libellé suit l'état.
pub struct PauseMenuItem(pub tauri::menu::MenuItem<tauri::Wry>);

fn set_pause_menu_label(app: &tauri::AppHandle, paused: bool) {
    if let Some(item) = app.try_state::<PauseMenuItem>() {
        let _ = item.0.set_text(if paused { "Réactiver le système" } else { "Suspendre le système" });
    }
}

pub struct ManagedState {
    pub engine: Arc<DictationEngine>,
    pub settings: Arc<RwLock<Settings>>,
    pub settings_path: std::path::PathBuf,
    pub model_dir: std::path::PathBuf,
    pub download_cancel: Arc<std::sync::atomic::AtomicBool>,
    pub download_pause: Arc<std::sync::atomic::AtomicBool>,
    pub probe: Mutex<Option<crate::audio::AudioCapture>>,
    pub history: Arc<crate::history::HistoryStore>,
    pub log_path: std::path::PathBuf,
    /// Collecte de données (opt-in) : `<données>/collecte`.
    pub collect_dir: std::path::PathBuf,
}

#[tauri::command]
pub fn get_state(state: State<'_, ManagedState>) -> String {
    state.engine.state().as_str().to_string()
}

#[tauri::command]
pub fn start_recording(
    app: tauri::AppHandle,
    start: State<'_, ManagedState>,
) -> Result<(), String> {
    start.engine.request_start()?;
    // Échap annule l'enregistrement : capté globalement SEULEMENT pendant
    // l'enregistrement (sinon on volerait la touche au reste du système).
    use std::str::FromStr;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
    if let Ok(sc) = Shortcut::from_str("escape") {
        let _ = app.global_shortcut().register(sc);
    }
    Ok(())
}

#[tauri::command]
pub fn stop_recording_async(state: State<'_, ManagedState>) -> Result<(), String> {
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || {
        let _ = engine.request_stop();
    });
    Ok(())
}

#[tauri::command]
pub fn stop_recording(state: State<'_, ManagedState>) -> Result<(), String> {
    state.engine.request_stop()
}

#[tauri::command]
pub fn get_settings(state: State<'_, ManagedState>) -> Settings {
    state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

#[tauri::command]
pub fn save_settings(
    app: tauri::AppHandle,
    state: State<'_, ManagedState>,
    settings: Settings,
) -> Result<(), String> {
    let old_settings = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    *state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner) = settings.clone();
    Settings::save(&state.settings_path, &settings).map_err(|e| e.to_string())?;
    crate::sounds::configure(settings.sounds_enabled, settings.sound_volume);
    // La langue fait partie du contexte du modèle : recharger si elle a changé.
    if old_settings.theme != settings.theme {
        let _ = set_window_theme(app.clone(), settings.theme.clone());
    }
    if old_settings.language != settings.language {
        if let Err(e) = state.engine.reload_model() {
            log::warn!("Reload after language change failed: {e}");
        }
    }
    // Réenregistrer les hotkeys (record ET pause) si elles ont changé :
    use std::str::FromStr;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    if let Ok(sc) = Shortcut::from_str(&settings.hotkey) {
        gs.register(sc).map_err(|e| e.to_string())?;
    }
    if let Ok(sc) = Shortcut::from_str(&settings.hotkey_pause) {
        gs.register(sc).map_err(|e| format!("pause hotkey: {e}"))?;
    }
    if let Ok(sc) = Shortcut::from_str(&settings.hotkey_session) {
        gs.register(sc).map_err(|e| format!("session hotkey: {e}"))?;
    }
    Ok(())
}

#[derive(serde::Serialize, Clone)]
pub struct CatalogEntry {
    #[serde(flatten)]
    pub info: crate::models::ModelInfo,
    pub installed: bool,
    pub active: bool,
}

#[tauri::command]
pub fn catalog_state(state: State<'_, ManagedState>) -> Vec<CatalogEntry> {
    let active = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
    crate::models::catalog()
        .into_iter()
        .map(|m| CatalogEntry {
            installed: crate::models::is_installed(&state.model_dir, &m.id),
            active: m.id == active,
            info: m,
        })
        .collect()
}

#[tauri::command]
pub fn download_model(
    app: tauri::AppHandle,
    state: State<'_, ManagedState>,
    repo: String,
    id: String,
) -> Result<(), String> {
    use std::sync::atomic::AtomicBool;
    use tauri::Emitter;

    let model = crate::models::ModelInfo {
        id: id.clone(),
        repo: repo.clone(),
        name: id.clone(),
        description: String::new(),
        size_mb: 0,
        kind: if id.ends_with(".gguf") {
            "gguf"
        } else if id.ends_with(".bin") {
            "whisper"
        } else {
            "streaming"
        },
    };
    let dir = state.model_dir.clone();
    let cancel = Arc::clone(&state.download_cancel);
    let pause = Arc::clone(&state.download_pause);
    cancel.store(false, std::sync::atomic::Ordering::Relaxed);
    pause.store(false, std::sync::atomic::Ordering::Relaxed);
    let id = model.id.clone();

    let dir2 = dir.clone();
    std::thread::spawn(move || {
        let progress_app = app.clone();
        let done_app = app.clone();
        let id_prog = id.clone();
        let result = if model.kind == "streaming" {
            crate::models::download_dir(&dir2, &model, move |d, t| {
                let _ = progress_app.emit(
                    "download-progress",
                    serde_json::json!({ "id": id_prog, "downloaded": d, "total": t }),
                );
            }, cancel, pause)
        } else {
            crate::models::download(
            &dir,
            &model,
            move |downloaded, total| {
                let _ = progress_app.emit(
                    "download-progress",
                    serde_json::json!({ "id": id_prog, "downloaded": downloaded, "total": total }),
                );
            },
            cancel,
            pause,
        )
        };
        match result {
            Ok(_) => {
                activate_if_first(&done_app, &id);
                let _ = done_app.emit("download-done", id);
            }
            Err(e) => { let _ = done_app.emit("download-error", serde_json::json!({ "id": id, "error": e.0 })); }
        }
    });
    Ok(())
}

/// Modèle de transcription téléchargé alors que le modèle choisi n'est pas
/// sur le disque (1er téléchargement : Small par défaut jamais installé) :
/// il devient le modèle actif, sinon les dictées resteraient refusées.
fn activate_if_first(app: &tauri::AppHandle, id: &str) {
    if id == crate::diarize::FILE {
        return; // modèle de diarisation, pas de transcription
    }
    let state = app.state::<ManagedState>();
    let current = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
    if state.engine.model_installed(&current) {
        return;
    }
    log::info!("modèle choisi absent ({current}) : {id} devient le modèle actif");
    if let Err(e) = set_model(state, id.to_string()) {
        log::warn!("activation de {id} impossible : {e}");
    }
}

/// Le modèle choisi est-il téléchargé ? (bandeau « Télécharge un modèle »)
#[tauri::command]
pub fn model_ready(state: State<'_, ManagedState>) -> serde_json::Value {
    let model = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name.clone();
    serde_json::json!({ "model": model, "ready": state.engine.model_installed(&model) })
}

#[tauri::command]
pub fn cancel_download(state: State<'_, ManagedState>) {
    state
        .download_cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub fn pause_download(state: State<'_, ManagedState>) {
    state
        .download_pause
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub fn set_model(state: State<'_, ManagedState>, id: String) -> Result<(), String> {
    if !crate::models::is_installed(&state.model_dir, &id) {
        return Err(format!("Modèle non installé: {id}"));
    }
    state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner).model_name = id.clone();
    Settings::save(&state.settings_path, &state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner))
        .map_err(|e| e.to_string())?;
    // Ne JAMAIS attendre le lock du modèle sur le thread appelant (UI) :
    // le reload tourne dans son thread, l'UI est notifiée par model-status.
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || {
        if let Err(e) = engine.reload_model() {
            log::warn!("Model reload failed: {e}");
        }
    });
    Ok(())
}

#[tauri::command]
pub fn unload_model(state: State<'_, ManagedState>) {
    state.engine.unload_model();
}

#[tauri::command]
pub fn list_audio_devices() -> Vec<String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let mut v = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(n) = d.name() {
                v.push(n);
            }
        }
    }
    v
}

#[tauri::command]
pub fn start_level_probe(app: tauri::AppHandle, state: State<'_, ManagedState>) -> Result<(), String> {
    use tauri::Emitter;
    let mut guard = state.probe.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.is_some() {
        return Ok(()); // déjà actif
    }
    let emit_app = app.clone();
    let cap = crate::audio::AudioCapture::start(
        move |rms, _chunk| { let _ = emit_app.emit("audio-level", rms); },
        None,
    )?;
    *guard = Some(cap);
    Ok(())
}

#[tauri::command]
pub fn stop_level_probe(state: State<'_, ManagedState>) {
    if let Some(cap) = state.probe.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
        let _ = cap.stop();
    }
}

#[tauri::command]
pub fn play_sound(state: State<'_, ManagedState>, kind: String) {
    let s = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    crate::sounds::configure(s.sounds_enabled, s.sound_volume);
    let k = match kind.as_str() {
        "start" => crate::sounds::SoundKind::Start,
        "stop" => crate::sounds::SoundKind::Stop,
        "done" => crate::sounds::SoundKind::Done,
        "pause" => crate::sounds::SoundKind::Pause,
        "resume" => crate::sounds::SoundKind::Resume,
        _ => crate::sounds::SoundKind::Reject,
    };
    crate::sounds::play(k);
}

#[tauri::command]
pub fn history_list(state: State<'_, ManagedState>, query: String, limit: u32) -> Result<Vec<crate::history::HistoryEntry>, String> {
    state.history.list(&query, limit)
}

#[tauri::command]
pub fn history_delete(state: State<'_, ManagedState>, id: i64) -> Result<(), String> {
    state.history.delete(id)
}

#[tauri::command]
pub fn history_clear(state: State<'_, ManagedState>) -> Result<(), String> {
    state.history.clear()
}

/// Réinsère une entrée d'historique dans l'app au focus (comme une dictée).
#[tauri::command]
pub fn history_reinsert(state: State<'_, ManagedState>, id: i64) -> Result<(), String> {
    let entries = state.history.list("", 500)?;
    let entry = entries.into_iter().find(|e| e.id == id).ok_or("Introuvable")?;
    let inserter = state.engine.inserter();
    inserter.insert(&entry.text)
}

#[tauri::command]
pub fn history_copy(state: State<'_, ManagedState>, id: i64) -> Result<(), String> {
    let entries = state.history.list("", 500)?;
    let entry = entries.into_iter().find(|e| e.id == id).ok_or("Introuvable")?;
    crate::clipboard::copy(&entry.text)
}

#[tauri::command]
pub fn reset_settings(state: State<'_, ManagedState>) -> Result<Settings, String> {
    let mut fresh = Settings::default();
    // L'identifiant de collecte suit la personne : le garder évite qu'elle
    // apparaisse comme un nouveau contributeur.
    fresh.collect_contributor =
        state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).collect_contributor.clone();
    *state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner) = fresh.clone();
    Settings::save(&state.settings_path, &fresh).map_err(|e| e.to_string())?;
    Ok(fresh)
}

#[tauri::command]
pub fn system_info(state: State<'_, ManagedState>) -> serde_json::Value {
    serde_json::json!({
        // Libellés affichés tels quels dans Paramètres > À propos.
        "Version": env!("CARGO_PKG_VERSION"),
        "Moteur": "transcribe.cpp 0.6.0 (ggml, CUDA)",
        "Modèle": state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).model_name,
        "Langue": state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).language,
    })
}

#[tauri::command]
pub fn get_log_tail(state: State<'_, ManagedState>, lines: u32) -> Vec<String> {
    crate::logging::tail(&state.log_path, lines.max(10) as usize)
}

#[tauri::command]
pub fn set_log_level(state: State<'_, ManagedState>, level: String) -> Result<(), String> {
    let lf = match level.as_str() {
        "off" => log::LevelFilter::Off,
        "error" => log::LevelFilter::Error,
        "warn" => log::LevelFilter::Warn,
        "debug" => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    };
    crate::logging::set_level(lf);
    state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner).log_level = level;
    Settings::save(&state.settings_path, &state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner))
        .map_err(|e| e.to_string())
}

/// Démarre ou arrête une session (raccourci global et bouton de l'onglet).
pub fn session_toggle_impl(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<ManagedState>();
    if state.engine.is_paused() {
        crate::sounds::play(crate::sounds::SoundKind::Reject);
        return Err("Système suspendu".into());
    }
    let s = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let diarize = (s.session_diarize && crate::models::is_installed(&state.model_dir, crate::diarize::FILE))
        .then(|| crate::session::DiarizeConfig {
            model: crate::models::resolve_model(&state.model_dir, crate::diarize::FILE),
            backend: s.engine_backend.clone(),
        });
    let mgr = app.state::<Arc<crate::session::SessionManager>>();
    // Démarrage sans modèle : même règle que la dictée (page Modèles).
    if !mgr.is_running() && !state.engine.model_installed(&s.model_name) {
        crate::sounds::play(crate::sounds::SoundKind::Reject);
        crate::ask_model_download(app, &s.model_name);
        return Err(format!("Modèle non téléchargé : {}", s.model_name));
    }
    mgr.toggle(crate::session_audio::SessionSource::parse(&s.session_source), s.audio_device, diarize)
}

#[derive(serde::Serialize)]
pub struct DiarizeModelInfo {
    installed: bool,
    repo: &'static str,
    id: &'static str,
    size_mb: u64,
}

/// Modèle de diarisation des sessions (Nemotron 3) : présence et source.
#[tauri::command]
pub fn diarize_model_info(state: State<'_, ManagedState>) -> DiarizeModelInfo {
    DiarizeModelInfo {
        installed: crate::models::is_installed(&state.model_dir, crate::diarize::FILE),
        repo: crate::diarize::REPO,
        id: crate::diarize::FILE,
        size_mb: crate::diarize::SIZE_MB,
    }
}

#[tauri::command]
pub fn session_toggle(app: tauri::AppHandle) -> Result<(), String> {
    session_toggle_impl(&app)
}

#[tauri::command]
pub fn session_status(app: tauri::AppHandle) -> bool {
    app.state::<Arc<crate::session::SessionManager>>().is_running()
}

#[tauri::command]
pub fn open_sessions_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = app.state::<Arc<crate::session::SessionManager>>().dir().clone();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(dir.as_os_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Chemin d'une session enregistrée à partir de son nom de fichier (refuse
/// tout ce qui n'est pas un simple `session-….txt` du dossier des sessions).
fn session_file(app: &tauri::AppHandle, name: &str) -> Result<std::path::PathBuf, String> {
    if !crate::session::is_session_file_name(name) {
        return Err(format!("Nom de session invalide : {name}"));
    }
    let path = app.state::<Arc<crate::session::SessionManager>>().dir().join(name);
    if !path.is_file() {
        return Err("Cette session n'existe plus.".into());
    }
    Ok(path)
}

/// Sessions enregistrées, les plus récentes d'abord (page Sessions).
#[tauri::command]
pub fn list_sessions(app: tauri::AppHandle) -> Result<Vec<crate::session::SessionEntry>, String> {
    let dir = app.state::<Arc<crate::session::SessionManager>>().dir().clone();
    crate::session::list(&dir).map_err(|e| e.to_string())
}

/// Texte complet d'une session enregistrée.
#[tauri::command]
pub fn read_session(app: tauri::AppHandle, name: String) -> Result<String, String> {
    std::fs::read_to_string(session_file(&app, &name)?).map_err(|e| e.to_string())
}

/// Ouvre une session dans l'éditeur de texte par défaut, ou (reveal) la
/// sélectionne dans l'Explorateur.
#[tauri::command]
pub fn open_session(app: tauri::AppHandle, name: String, reveal: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let path = session_file(&app, &name)?;
    let mut cmd = std::process::Command::new("explorer");
    if reveal {
        // « /select, » et le chemin forment UN argument que l'Explorateur
        // analyse lui-même : pas d'échappement Rust autour.
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
    } else {
        cmd.arg(path.as_os_str());
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// État de la collecte de données pour la page Paramètres.
#[derive(serde::Serialize)]
pub struct CollectInfo {
    enabled: bool,
    contributor: String,
    #[serde(flatten)]
    stats: crate::collect::Stats,
}

fn collect_info_of(state: &ManagedState) -> CollectInfo {
    let s = state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    CollectInfo {
        enabled: s.data_collection,
        contributor: s.collect_contributor.clone(),
        stats: crate::collect::stats(&state.collect_dir),
    }
}

#[tauri::command]
pub fn collect_info(state: State<'_, ManagedState>) -> CollectInfo {
    collect_info_of(&state)
}

/// Active/désactive la collecte ; crée l'identifiant anonyme à la 1re
/// activation.
#[tauri::command]
pub fn set_collect(state: State<'_, ManagedState>, on: bool) -> Result<CollectInfo, String> {
    {
        let mut s = state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        s.data_collection = on;
        if on && s.collect_contributor.is_empty() {
            s.collect_contributor = crate::collect::new_contributor_id();
        }
    }
    Settings::save(&state.settings_path, &state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner))
        .map_err(|e| e.to_string())?;
    log::info!("collecte de données {}", if on { "activée" } else { "désactivée" });
    Ok(collect_info_of(&state))
}

/// Exporte toute la collecte dans un zip (`dest` choisi par l'utilisateur) ;
/// retourne le nombre de paires exportées.
#[tauri::command]
pub async fn collect_export(state: State<'_, ManagedState>, dest: String) -> Result<usize, String> {
    let dir = state.collect_dir.clone();
    let n = tauri::async_runtime::spawn_blocking(move || crate::collect::export_zip(&dir, std::path::Path::new(&dest)))
        .await
        .map_err(|e| e.to_string())??;
    log::info!("collecte : {n} paire(s) exportée(s)");
    Ok(n)
}

/// Supprime toutes les données collectées.
#[tauri::command]
pub fn collect_clear(state: State<'_, ManagedState>) -> Result<CollectInfo, String> {
    crate::collect::clear(&state.collect_dir).map_err(|e| e.to_string())?;
    log::info!("collecte : données supprimées");
    Ok(collect_info_of(&state))
}

#[tauri::command]
pub fn open_collect_folder(state: State<'_, ManagedState>) -> Result<(), String> {
    std::fs::create_dir_all(&state.collect_dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(state.collect_dir.as_os_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn open_logs_folder(app: tauri::AppHandle, state: State<'_, ManagedState>) -> Result<(), String> {
    let dir = state
        .log_path
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_else(|| state.log_path.clone());
    let _ = dir;
    // Ouvre l'Explorateur sur le dossier des logs.
    std::process::Command::new("explorer")
        .arg(dir.as_os_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    let _ = app;
    Ok(())
}

#[tauri::command]
pub fn pause_system(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<ManagedState>();
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || engine.pause());
    state.engine.mark_paused();
    // La hotkey d'enregistrement RESTE enregistrée : pendant la pause, son
    // handler signale « système suspendu » au lieu de lancer une dictée.
    crate::sounds::play(crate::sounds::SoundKind::Pause);
    set_pause_menu_label(&app, true);
    Ok(())
}

#[tauri::command]
pub fn resume_system(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<ManagedState>();
    let engine = Arc::clone(&state.engine);
    std::thread::spawn(move || engine.resume());
    state.engine.mark_resumed();
    crate::sounds::play(crate::sounds::SoundKind::Resume);
    set_pause_menu_label(&app, false);
    Ok(())
}

#[tauri::command]
pub async fn hf_search(query: String) -> Result<Vec<crate::models::HfRepo>, String> {
    // Appel réseau (1-2 s) : async + spawn_blocking, sinon l'UI freeze à
    // l'entrée de la page Modèles (command synchrone = main thread).
    tauri::async_runtime::spawn_blocking(move || crate::models::search_repos(&query))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn hf_files(repo: String) -> Result<Vec<crate::models::HfFile>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::models::repo_files(&repo))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_window_theme(app: tauri::AppHandle, theme: String) -> Result<(), String> {
    use tauri::Manager;
    use tauri::Theme;
    let t = match theme.as_str() {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None, // system : suit Windows
    };
    for label in ["main", "overlay"] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.set_theme(t);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn position_overlay(app: tauri::AppHandle, state: State<'_, ManagedState>, position: String) -> Result<(), String> {
    state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner).overlay_position = position.clone();
    crate::settings::Settings::save(&state.settings_path, &state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner))
        .map_err(|e| e.to_string())?;
    // Repositionne immédiatement si l'overlay est visible (dictée en cours).
    let visible = state.engine.state() == crate::state::SystemState::Recording
        || state.engine.state() == crate::state::SystemState::Transcribing;
    if visible {
        crate::position_overlay(&app, &position);
    }
    Ok(())
}

#[tauri::command]
pub fn position_session_pill(app: tauri::AppHandle, state: State<'_, ManagedState>, position: String) -> Result<(), String> {
    state.settings.write().unwrap_or_else(std::sync::PoisonError::into_inner).session_pill_position = position.clone();
    crate::settings::Settings::save(&state.settings_path, &state.settings.read().unwrap_or_else(std::sync::PoisonError::into_inner))
        .map_err(|e| e.to_string())?;
    // Session en cours : la pastille bouge tout de suite.
    if state.engine.state() == crate::state::SystemState::Session {
        crate::place_session_pill(&app, &position);
    }
    Ok(())
}

#[tauri::command]
pub fn transcribe_file(app: tauri::AppHandle, state: State<'_, ManagedState>, path: String) -> Result<(), String> {
    use tauri::Emitter;
    let app2 = app.clone();
    let path2 = path.clone();
    std::thread::spawn(move || {
        // FSM refusée si une dictée est en cours — sinon décode et transcrit.
        let result = (|| -> Result<String, String> {
            let samples = crate::audio::decode_file_to_16k(std::path::Path::new(&path2))?;
            if samples.is_empty() {
                return Err("Fichier audio vide ou illisible".into());
            }
            app2.state::<ManagedState>().engine.transcribe_samples(&samples)
        })();
        let payload = match result {
            Ok(text) => serde_json::json!({ "path": path2, "text": text }),
            Err(e) => serde_json::json!({ "path": path2, "error": e }),
        };
        let _ = app2.emit("file-transcription-done", payload);
    });
    Ok(())
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    crate::clipboard::copy(&text)
}
