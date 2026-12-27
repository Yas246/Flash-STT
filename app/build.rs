/// onnxruntime (CoreML) appelle `__isPlatformVersionAtLeast`, qui vit dans la
/// bibliothèque d'exécution de clang. Rust lie avec `-nodefaultlibs` : sans
/// elle, le build release échoue sur Mac.
fn link_clang_runtime() {
    let out = std::process::Command::new("clang").arg("--print-runtime-dir").output();
    let Ok(out) = out else { return };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
        println!("cargo:rustc-link-search=native={dir}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_clang_runtime();
    }
    // transcribe-cpp-sys (feature cuda) compile ggml-cuda mais n'émet pas le
    // lien vers le runtime CUDA, le link échoue avec LNK2019 sinon.
    // Pièges gérés ici :
    // - CUDA_PATH peut pointer une version différente de celle du build :
    //   on prend TOUJOURS le toolkit le plus récent installé (lib↔DLL 12.9
    //   cohérentes, sinon STATUS_ENTRYPOINT_NOT_FOUND au chargement) ;
    // - cudart_static : le runtime est intégré à l'exe (aucune cudart64_12.dll
    //   à embarquer, aucun entrypoint fragile) ;
    // - delay-load nvcuda/cublas : un PC sans NVIDIA (ou sans les DLL) démarre
    //   normalement en CPU, ggml ne charge CUDA qu'à l'usage.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        emit_manifest();
        emit_icon();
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
            // On les copie dans dlls/, à joindre au paquet (voir README).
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
}

// Manifest Common-Controls v6 : sans lui, comctl32 charge en v5.82 ->
// DefSubclassProc manquant -> STATUS_ENTRYPOINT_NOT_FOUND au chargement.
// Le delay-load double cette protection : le loader ne vérifie plus son
// entrypoint au démarrage.
fn emit_manifest() {
    println!("cargo:rerun-if-changed=windows.manifest");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:windows.manifest");
    println!("cargo:rustc-link-lib=dylib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
}

// L'icône du fichier .exe (Explorateur, raccourcis, installeur) : une
// resource Win32 compilée par llvm-rc (livré avec LLVM, déjà requis pour
// bindgen) et liée au binaire comme un .res MSVC. Sans elle, Windows
// affiche l'icône générique sur flash-stt.exe.
fn emit_icon() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).to_path_buf();
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let ico = std::path::Path::new(&manifest).join("icons").join("icon.ico");
    let rc = out.join("app.rc");
    let res = out.join("app.res");
    std::fs::write(&rc, format!("1 ICON \"{}\"\n", ico.display())).unwrap();
    let llvm = std::env::var("LIBCLANG_PATH").map(std::path::PathBuf::from).ok().unwrap_or_else(|| std::path::PathBuf::from(r"C:\Program Files\LLVM\bin"));
    let llvm_rc = llvm.join("llvm-rc.exe");
    let done = std::process::Command::new(&llvm_rc).args(["/FO"]).arg(&res).arg(&rc).output();
    match done {
        Ok(o) if o.status.success() && res.exists() => println!("cargo:rustc-link-arg-bins={}", res.display()),
        Ok(o) => panic!("llvm-rc a échoué sur {} :\n{}", rc.display(), String::from_utf8_lossy(&o.stderr)),
        Err(e) => panic!("llvm-rc introuvable ({}): {e}", llvm_rc.display()),
    }
}
