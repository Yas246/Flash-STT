fn main() {
    emit_manifest();
    // transcribe-cpp-sys (feature cuda) compile ggml-cuda mais n'émet pas le
    // lien vers le runtime CUDA — le link échoue avec LNK2019 sinon.
    // Pièges gérés ici :
    // - CUDA_PATH peut pointer une version différente de celle du build :
    //   on prend TOUJOURS le toolkit le plus récent installé (lib↔DLL 12.9
    //   cohérentes, sinon STATUS_ENTRYPOINT_NOT_FOUND au chargement) ;
    // - cudart_static : le runtime est intégré à l'exe (aucune cudart64_12.dll
    //   à embarquer, aucun entrypoint fragile) ;
    // - delay-load nvcuda/cublas : un PC sans NVIDIA (ou sans les DLL) démarre
    //   normalement en CPU — ggml ne charge CUDA qu'à l'usage.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut lib_dir: Option<std::path::PathBuf> = None;
        if let Ok(entries) = std::fs::read_dir(r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA") {
            let mut dirs: Vec<_> = entries
                .flatten()
                .filter(|e| e.path().join("lib").join("x64").join("cudart_static.lib").exists())
                .map(|e| e.path())
                .collect();
            dirs.sort();
            if let Some(latest) = dirs.pop() {
                lib_dir = Some(latest.join("lib").join("x64"));
            }
        }
        if let Some(lib_dir) = lib_dir {
            println!("cargo:rustc-link-search=native={}", lib_dir.display());
            println!("cargo:rustc-link-lib=static=cudart_static");
            println!("cargo:rustc-link-lib=dylib=cuda");
            println!("cargo:rustc-link-lib=dylib=cublas");
            println!("cargo:rustc-link-lib=dylib=cublasLt");
            println!("cargo:rustc-link-lib=dylib=delayimp");
            for dll in ["nvcuda.dll", "cublas64_12.dll", "cublasLt64_12.dll"] {
                println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
            }
            // Les DLL cublas doivent être À CÔTÉ DE L'EXE chez l'utilisateur
            // final (sans toolkit, le loader ne les trouve pas dans le PATH).
            // On les copie dans dlls/ (chemin RELATIF dans bundle.resources —
            // un chemin absolu ferait le bundler recréer l'arborescence
            // C:\Program Files\... sous _root_, jamais trouvé par le loader).
            let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
            let dlls_dir = std::path::Path::new(&manifest_dir).join("dlls");
            std::fs::create_dir_all(&dlls_dir).ok();
            for dll in ["cublas64_12.dll", "cublasLt64_12.dll"] {
                let src = lib_dir.join("..").join("..").join("bin").join(dll);
                let dst = dlls_dir.join(dll);
                let need = std::fs::metadata(&dst)
                    .map(|m| {
                        std::fs::metadata(&src)
                            .map(|s| s.len() != m.len())
                            .unwrap_or(true)
                    })
                    .unwrap_or(true);
                if need {
                    std::fs::copy(&src, &dst).ok();
                }
                println!("cargo:rerun-if-changed={}", dst.display());
            }
        }
    }
    tauri_build::build()
}

// Manifest Common-Controls v6 : sans lui, les binaires de TEST (pas de
// manifest Tauri) chargent comctl32 v5.82 -> DefSubclassProc manquant ->
// STATUS_ENTRYPOINT_NOT_FOUND au chargement. Le bin app a déjà le manifest
// Tauri ; /MANIFESTINPUT fusionne, /MANIFEST:EMBED dupliqué est bénin.
fn emit_manifest() {
    // Manifest Common-Controls v6 pour les binaires de test : sans lui,
    // comctl32 charge en v5.82 -> DefSubclassProc manquant ->
    // STATUS_ENTRYPOINT_NOT_FOUND au chargement du lib test.
    // Le bin app a déjà la ressource manifest Tauri (un second /MANIFEST:EMBED
    // ferait échouer mt.exe) : on n'émet donc les args QUE quand la commande
    // de test demande explicitement FLASHSTT_TEST_BUILD=1, avec
    // `cargo test --lib` (le bin n'est alors pas linké).
    println!("cargo:rerun-if-env-changed=FLASHSTT_TEST_BUILD");
    if std::env::var("FLASHSTT_TEST_BUILD").as_deref() == Ok("1") {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:test.manifest");
    }
    // Double protection, INCONDITIONNELLE : delay-load de comctl32 — le
    // loader ne vérifie plus son entrypoint au chargement (les binaires de
    // test sans manifest Tauri chargeaient comctl32 v5.82, sans
    // DefSubclassProc -> STATUS_ENTRYPOINT_NOT_FOUND). Le bin app charge
    // ensuite la v6 via son manifest de ressource Tauri.
    println!("cargo:rustc-link-lib=dylib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
}
