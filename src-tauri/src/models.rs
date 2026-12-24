//! Catalogue de modèles (Hugging Face) + téléchargement avec progression.
//!
//! Le catalogue embarqué liste les modèles du repo officiel whisper.cpp ;
//! les URL pointent vers Hugging Face (resolve/main). La progression est
//! émise via un callback par chunks de 64 Ko.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, serde::Serialize)]
pub struct ModelInfo {
    pub id: String,        // nom de fichier (.bin) ou de dossier (streaming)
    pub repo: String,      // repo HF
    pub name: String,      // nom lisible
    pub description: String,
    pub size_mb: u64,
    pub kind: &'static str, // "whisper" | "streaming"
}

pub fn catalog() -> Vec<ModelInfo> {
    let mut v = Vec::new();
    let repo = "ggerganov/whisper.cpp".to_string();
    // Ordre = ordre d'affichage dans « Recommandés » : les meilleurs d'abord.
    let whisper_entries: Vec<(&str, &str, &str, u64)> = vec![
        ("ggml-large-v3-turbo-q5_0.bin", "Large v3 Turbo Q5_0 (recommandé)", "Le meilleur rapport qualité/vitesse : même précision que Large v3 Turbo, 2,5x plus rapide sur GPU NVIDIA, 1 Go de VRAM en moins (576 Mo). Idéal en dictée.", 574),
        ("ggml-small.bin", "Small", "Très bonne qualité de transcription française, rapide même sur CPU. Le léger de référence.", 466),
        ("ggml-large-v3-turbo.bin", "Large v3 Turbo", "Qualité quasi maximale (FP16), 8x plus rapide que Large. GPU conseillé.", 809),
        ("ggml-large-v3.bin", "Large v3", "La meilleure qualité Whisper. Lourd et lent sur CPU — GPU fortement conseillé.", 3100),
        ("ggml-medium.bin", "Medium", "Qualité supérieure, plus lent. Pour un usage sans contrainte de temps.", 1533),
        ("ggml-base.bin", "Base", "Rapide, qualité correcte pour usage simple. Bon compromis CPU modeste.", 145),
        ("ggml-tiny.bin", "Tiny", "Ultra rapide, qualité basique. Idéal pour tester ou machine très modeste.", 78),
    ];
    v.push(ModelInfo {
        id: "nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf".into(),
        repo: "handy-computer/nemotron-3.5-asr-streaming-0.6b-gguf".into(),
        name: "Nemotron 3.5 Streaming (GGUF)".into(),
        description: "Le même moteur que les apps de référence : GGUF Q8, streaming natif, 40 langues. Détecté automatiquement s'il est déjà en cache.".into(),
        size_mb: 717,
        kind: "gguf",
    });
    for (id, name, description, size_mb) in whisper_entries {
        v.push(ModelInfo { id: id.into(), repo: repo.clone(), name: name.into(), description: description.into(), size_mb, kind: "whisper" });
    }
    // Nemotron ONNX retiré du catalogue (décision 06-11) : il transcrit dans
    // le test isolé mais pas dans l'app (chargement ort à clarifier). Le code
    // NemotronTranscriber reste dormant. Le GGUF Nemotron couvre l'usage.
    // GGUF transcribe.cpp — détecte aussi le cache HF partagé (Handy, etc.).
    v.push(ModelInfo {
        id: "parakeet-unified-en-0.6b-Q8_0.gguf".into(),
        repo: "handy-computer/parakeet-unified-en-0.6b-gguf".into(),
        name: "Parakeet Unified EN (GGUF)".into(),
        description: "Anglais, 731 Mo, ultra-rapide sur CPU. Le modèle recommandé par les apps de référence pour l'anglais.".into(),
        size_mb: 731,
        kind: "gguf",
    });
    v
}

#[derive(Debug)]
pub struct DownloadError(pub String);

pub fn is_installed(models_dir: &Path, id: &str) -> bool {
    models_dir.join(id).exists() || hf_cache_model(id).is_some()
}

pub fn installed_list(models_dir: &Path) -> Vec<String> {
    catalog()
        .iter()
        .filter(|m| is_installed(models_dir, &m.id))
        .map(|m| m.id.clone())
        .collect()
}

/// Télécharge un modèle avec progression : `on_progress(downloaded, total)`.
/// Écrit dans `<dir>/<id>.part` puis renomme — un download interrompu ne
/// laisse jamais un fichier corrompu prétendument complet.
pub fn download(
    models_dir: &Path,
    model: &ModelInfo,
    on_progress: impl Fn(u64, u64) + Send + 'static,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
) -> Result<PathBuf, DownloadError> {
    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        model.repo, model.id
    );
    let dest = models_dir.join(&model.id);
    let part = models_dir.join(format!("{}.part", model.id));

    // Reprise : un .part existant -> requête Range (HF supporte 206). Si le
    // serveur ignore le Range (réponse 200 pleine), on repart de zéro.
    let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let mut request = ureq::get(&url);
    if existing > 0 {
        request = request.set("Range", &format!("bytes={}-", existing));
    }
    let response = request
        .call()
        .map_err(|e| DownloadError(format!("Requête HF: {e}")))?;
    let resume_ok = existing > 0 && response.status() == 206;
    let base = if resume_ok { existing } else { 0 };
    let total = response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|l| l + base)
        .unwrap_or(model.size_mb as u64 * 1024 * 1024);

    let mut reader = response.into_reader();
    let mut file = if resume_ok {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|e| DownloadError(format!("Réouverture .part: {e}")))
    } else {
        std::fs::File::create(&part).map_err(|e| DownloadError(format!("Création fichier: {e}")))
    }?;
    let mut downloaded = base;

    let mut buf = [0u8; 65536];
    use std::io::Read;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err(DownloadError("annulé".into()));
        }
        if pause.load(Ordering::Relaxed) {
            // Pause : on garde le .part — la reprise repartira en Range HTTP.
            drop(file);
            pause.store(false, Ordering::Relaxed);
            return Err(DownloadError("paused".into()));
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                use std::io::Write;
                file.write_all(&buf[..n])
                    .map_err(|e| DownloadError(format!("Écriture: {e}")))?;
                downloaded += n as u64;
                on_progress(downloaded, total);
            }
            Err(e) => return Err(DownloadError(format!("Lecture: {e}"))),
        }
    }
    drop(file);
    std::fs::rename(&part, &dest)
        .map_err(|e| DownloadError(format!("Finalisation: {e}")))?;
    Ok(dest)
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct HfRepo {
    pub repo: String,
    pub downloads: u64,
    pub likes: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct HfFile {
    pub file: String,
    pub size_mb: u64,
    pub repo: String,
}

/// Recherche de repos sur l'API Hugging Face — SANS filtre par nom : des
/// modèles custom ne contiennent aucun mot-clé connu. Le tri se fait sur les
/// téléchargements ; la compatibilité est vérifiée au niveau des FICHIERS
/// (.bin/.ggml/.gguf) quand on déplie un repo.
pub fn search_repos(query: &str) -> Result<Vec<HfRepo>, String> {
    let q = query.trim();
    let url = if q.is_empty() {
        // Pas de terme : les modèles les plus téléchargés de la plateforme.
        "https://huggingface.co/api/models?limit=25&sort=downloads&direction=-1".to_string()
    } else {
        format!(
            "https://huggingface.co/api/models?search={}&limit=25&sort=downloads&direction=-1",
            urlencode(q)
        )
    };
    let resp = ureq::get(&url).call().map_err(|e| format!("API HF: {e}"))?;
    let json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Réponse HF invalide: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = json.as_array() {
        for item in arr {
            let id = item["modelId"]
                .as_str()
                .or_else(|| item["id"].as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                continue;
            }
            out.push(HfRepo {
                repo: id,
                downloads: item["downloads"].as_u64().unwrap_or(0),
                likes: item["likes"].as_u64().unwrap_or(0),
            });
        }
    }
    Ok(out)
}

/// Liste les fichiers compatibles (.bin / .ggml) d'un repo HF.
pub fn repo_files(repo: &str) -> Result<Vec<HfFile>, String> {
    let url = format!("https://huggingface.co/api/models/{}/tree/main", repo);
    let resp = ureq::get(&url).call().map_err(|e| format!("API HF: {e}"))?;
    let json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Réponse HF invalide: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = json.as_array() {
        for item in arr {
            let path = item["path"].as_str().unwrap_or("").to_string();
            let low = path.to_lowercase();
            // Formats supportés par les moteurs : whisper.cpp (.bin/.ggml)
            // ET GGUF (transcribe.cpp — Nemotron, Parakeet, Whisper GGUF…).
            if !(low.ends_with(".bin") || low.ends_with(".ggml") || low.ends_with(".gguf")) {
                continue;
            }
            out.push(HfFile {
                size_mb: item["size"].as_u64().unwrap_or(0) / (1024 * 1024),
                file: path,
                repo: repo.to_string(),
            });
        }
    }
    out.sort_by_key(|f| f.size_mb);
    Ok(out)
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Télécharge tous les fichiers d'un sous-dossier HF (modèles streaming
/// multi-fichiers : encoder.onnx, .data, tokenizer...). Progression agrégée.
pub fn download_dir(
    models_dir: &Path,
    model: &ModelInfo,
    on_progress: impl Fn(u64, u64) + Send + 'static,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
) -> Result<PathBuf, DownloadError> {
    use serde_json::Value;
    let api = format!(
        "https://huggingface.co/api/models/{}/tree/main/{}",
        model.repo, model.id
    );
    let resp = ureq::get(&api).call().map_err(|e| DownloadError(format!("API HF: {e}")))?;
    let json: Value = resp.into_json().map_err(|e| DownloadError(format!("HF: {e}")))?;
    let arr = json.as_array().ok_or_else(|| DownloadError("tree invalide".into()))?;

    struct F { name: String, size: u64 }
    let mut files: Vec<F> = Vec::new();
    for item in arr {
        if item["type"].as_str() != Some("file") {
            continue;
        }
        files.push(F {
            name: item["path"].as_str().unwrap_or("").to_string(),
            size: item["size"].as_u64().unwrap_or(0),
        });
    }
    if files.is_empty() {
        return Err(DownloadError("aucun fichier dans le dossier".into()));
    }
    let total: u64 = files.iter().map(|f| f.size).sum();
    let dest = models_dir.join(&model.id);
    std::fs::create_dir_all(&dest).map_err(|e| DownloadError(format!("Dossier: {e}")))?;

    let mut done: u64 = 0;
    for f in &files {
        let url = format!(
            "https://huggingface.co/{}/resolve/main/{}/{}",
            model.repo, model.id, f.name
        );
        let resp = ureq::get(&url).call().map_err(|e| DownloadError(format!("HF: {e}")))?;
        let mut reader = resp.into_reader();
        let target = dest.join(&f.name);
        let mut out = std::fs::File::create(&target)
            .map_err(|e| DownloadError(format!("Creation: {e}")))?;
        let mut buf = [0u8; 65536];
        use std::io::Read;
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(out);
                let _ = std::fs::remove_dir_all(&dest);
                return Err(DownloadError("annule".into()));
            }
            if pause.load(Ordering::Relaxed) {
                // Pause multi-fichiers : on garde ce qui est déjà là (dossier),
                // la reprise relance le téléchargement complet des fichiers
                // restants (les .onnx/.data incomplets sont retéléchargés).
                drop(out);
                pause.store(false, Ordering::Relaxed);
                return Err(DownloadError("paused".into()));
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    use std::io::Write;
                    out.write_all(&buf[..n]).map_err(|e| DownloadError(format!("Ecriture: {e}")))?;
                    done += n as u64;
                    on_progress(done, total);
                }
                Err(e) => return Err(DownloadError(format!("Lecture: {e}"))),
            }
        }
    }
    Ok(dest)
}

/// Résout un modèle : dossier `models/` d'abord, puis le cache Hugging Face
/// partagé (un GGUF téléchargé par une autre app — ex. Handy — est détecté
/// automatiquement, sans copie).
pub fn resolve_model(models_dir: &Path, id: &str) -> PathBuf {
    let local = models_dir.join(id);
    if local.exists() {
        return local;
    }
    if let Some(cache) = hf_cache_model(id) {
        return cache;
    }
    local
}

/// Cherche `<hf_cache>/models--<org>--<name>/snapshots/*/<file>` pour un
/// identifiant de fichier GGUF handy-computer (ex. nemotron-...-Q8_0.gguf).
fn hf_cache_model(file_id: &str) -> Option<PathBuf> {
    if !file_id.ends_with(".gguf") {
        return None;
    }
    // On scanne les repos handy-computer du cache pour ce nom de fichier.
    let hub = home_dir()?.join(".cache").join("huggingface").join("hub");
    let entries = std::fs::read_dir(&hub).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("models--handy-computer--") {
            continue;
        }
        let snapshots = entry.path().join("snapshots");
        if let Ok(snap) = std::fs::read_dir(&snapshots) {
            for snap_dir in snap.flatten() {
                let candidate = snap_dir.path().join(file_id);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}
