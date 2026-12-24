//! Banc de mesure hors application (profil release) : où partent la RAM et la
//! VRAM au chargement, temps de transcription, occupation GPU/CPU, et
//! comportement du streaming natif selon la taille des chunks.
//!
//!   cargo build --release --example stream_bench
//!   target/release/examples/stream_bench.exe <modèle> <wav 16 kHz mono>
//!
//! Un processus par modèle : les mesures de mémoire n'ont de sens que sur un
//! processus neuf. Outil de développement, sans lien avec l'application.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, Session, StreamOptions};

// ---- Mesures du processus (Win32) ----

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    fn GetProcessTimes(
        process: *mut core::ffi::c_void,
        created: *mut i64,
        exited: *mut i64,
        kernel: *mut i64,
        user: *mut i64,
    ) -> i32;
    fn K32GetProcessMemoryInfo(
        process: *mut core::ffi::c_void,
        counters: *mut MemoryCounters,
        cb: u32,
    ) -> i32;
    fn VirtualQuery(address: *const core::ffi::c_void, mbi: *mut MemoryBasicInfo, len: usize) -> usize;
}

// Les bibliothèques CUDA que notre build.rs lie à l'application ne sont pas
// transmises aux exemples : on les déclare ici. Elles ne sont liées que si
// un symbole du bloc est utilisé (voir `touch_cuda_libs`).
#[link(name = "cudart_static", kind = "static")]
#[link(name = "cuda")]
#[link(name = "cublas")]
#[link(name = "cublasLt")]
unsafe extern "C" {
    fn cudaDeviceSynchronize() -> i32;
    fn cuInit(flags: u32) -> i32;
    fn cublasCreate_v2(handle: *mut *mut core::ffi::c_void) -> i32;
    fn cublasLtCreate(handle: *mut *mut core::ffi::c_void) -> i32;
}

// Le banc hérite des `/DELAYLOAD` émis par le build.rs sans la bibliothèque
// qui les accompagne.
#[link(name = "delayimp")]
unsafe extern "C" {
    fn __delayLoadHelper2(dll: *const u8, proc_name: *const u8) -> *mut core::ffi::c_void;
}

fn touch_cuda_libs() {
    unsafe {
        // Appel réel, sans effet : le contexte CUDA est déjà initialisé.
        let _ = cudaDeviceSynchronize();
        let driver: unsafe extern "C" fn(u32) -> i32 = cuInit;
        let blas: unsafe extern "C" fn(*mut *mut core::ffi::c_void) -> i32 = cublasCreate_v2;
        let blas_lt: unsafe extern "C" fn(*mut *mut core::ffi::c_void) -> i32 = cublasLtCreate;
        let helper: unsafe extern "C" fn(*const u8, *const u8) -> *mut core::ffi::c_void = __delayLoadHelper2;
        let _ = (driver, blas, blas_lt, helper);
    }
}

#[repr(C)]
struct MemoryCounters {
    cb: u32,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged_pool: usize,
    quota_paged_pool: usize,
    quota_peak_non_paged_pool: usize,
    quota_non_paged_pool: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private_bytes: usize,
}

#[repr(C)]
struct MemoryBasicInfo {
    base_address: usize,
    allocation_base: usize,
    allocation_protect: u32,
    partition_id: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

const MIB: f64 = 1048576.0;

#[derive(Clone, Copy)]
struct Snap {
    cpu: f64,
    resident: f64,
    private: f64,
}

/// Temps CPU consommé, mémoire résidente et engagement privé du processus.
fn snap() -> Snap {
    unsafe {
        let process = GetCurrentProcess();
        let (mut created, mut exited, mut kernel, mut user) = (0i64, 0i64, 0i64, 0i64);
        GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        let mut m = MemoryCounters {
            cb: std::mem::size_of::<MemoryCounters>() as u32,
            page_faults: 0,
            peak_working_set: 0,
            working_set: 0,
            quota_peak_paged_pool: 0,
            quota_paged_pool: 0,
            quota_peak_non_paged_pool: 0,
            quota_non_paged_pool: 0,
            pagefile: 0,
            peak_pagefile: 0,
            private_bytes: 0,
        };
        K32GetProcessMemoryInfo(process, &mut m, m.cb);
        Snap {
            cpu: (kernel + user) as f64 / 1e7,
            resident: m.working_set as f64 / MIB,
            private: m.private_bytes as f64 / MIB,
        }
    }
}

/// Engagement privé du processus, groupé par taille d'allocation (les plus
/// grosses contributions d'abord) : `(Mo par allocation, nombre)`.
fn private_allocations() -> Vec<(u64, usize)> {
    unsafe {
        let mut by_base: HashMap<usize, usize> = HashMap::new();
        let mut addr = 0x10000usize;
        let max = 0x0000_7FFF_FFFE_FFFFusize;
        let mut mbi = MemoryBasicInfo {
            base_address: 0,
            allocation_base: 0,
            allocation_protect: 0,
            partition_id: 0,
            region_size: 0,
            state: 0,
            protect: 0,
            kind: 0,
        };
        while addr < max {
            if VirtualQuery(addr as *const _, &mut mbi, std::mem::size_of::<MemoryBasicInfo>()) == 0 {
                break;
            }
            // MEM_COMMIT + MEM_PRIVATE
            if mbi.state == 0x1000 && mbi.kind == 0x20000 {
                *by_base.entry(mbi.allocation_base).or_insert(0) += mbi.region_size;
            }
            addr += mbi.region_size;
        }
        let mut by_size: HashMap<u64, usize> = HashMap::new();
        for bytes in by_base.values() {
            *by_size.entry((*bytes as f64 / MIB).round() as u64).or_insert(0) += 1;
        }
        let mut v: Vec<(u64, usize)> = by_size.into_iter().collect();
        v.sort_by(|a, b| (b.0 * b.1 as u64).cmp(&(a.0 * a.1 as u64)));
        v.truncate(5);
        v
    }
}

fn fmt_allocs(v: &[(u64, usize)]) -> String {
    v.iter().map(|(mib, n)| format!("{mib} Mo x{n}")).collect::<Vec<_>>().join(", ")
}

// ---- Échantillonnage du GPU ----

struct GpuSample {
    t: Instant,
    util: f64,
    mem_mib: f64,
}

type GpuLog = Arc<Mutex<Vec<GpuSample>>>;

fn start_gpu_sampler() -> (GpuLog, Arc<AtomicBool>) {
    let log: GpuLog = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (log2, stop2) = (Arc::clone(&log), Arc::clone(&stop));
    std::thread::spawn(move || {
        while !stop2.load(Ordering::Relaxed) {
            let out = std::process::Command::new("nvidia-smi")
                .args(["--query-gpu=utilization.gpu,memory.used", "--format=csv,noheader,nounits"])
                .output();
            if let Ok(out) = out {
                let s = String::from_utf8_lossy(&out.stdout);
                let mut it = s.trim().split(',');
                if let (Some(u), Some(m)) = (it.next(), it.next()) {
                    if let (Ok(u), Ok(m)) = (u.trim().parse::<f64>(), m.trim().parse::<f64>()) {
                        log2.lock().unwrap().push(GpuSample { t: Instant::now(), util: u, mem_mib: m });
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    });
    (log, stop)
}

/// (occupation GPU moyenne, max, VRAM max) entre deux instants.
fn gpu_stats(log: &GpuLog, t0: Instant, t1: Instant) -> (f64, f64, f64) {
    let s = log.lock().unwrap();
    let v: Vec<&GpuSample> = s.iter().filter(|g| g.t >= t0 && g.t <= t1).collect();
    if v.is_empty() {
        return (f64::NAN, f64::NAN, f64::NAN);
    }
    let avg = v.iter().map(|g| g.util).sum::<f64>() / v.len() as f64;
    let max = v.iter().map(|g| g.util).fold(0.0, f64::max);
    let mem = v.iter().map(|g| g.mem_mib).fold(0.0, f64::max);
    (avg, max, mem)
}

fn num(v: f64) -> String {
    if v.is_nan() { "n/a".into() } else { format!("{v:.0}") }
}

/// Exécute `f` et affiche ce qu'elle a coûté : durée, temps CPU (et son
/// équivalent en cœurs occupés), GPU, VRAM, RAM.
fn phase<T>(gpu: &GpuLog, name: &str, f: impl FnOnce() -> T) -> (T, f64) {
    let before = snap();
    let t0 = Instant::now();
    let out = f();
    let t1 = Instant::now();
    let after = snap();
    let (g_avg, g_max, g_mem) = gpu_stats(gpu, t0, t1);
    let wall = (t1 - t0).as_secs_f64();
    let cpu = after.cpu - before.cpu;
    println!(
        "PHASE {name} | duree {wall:.3} s | CPU {cpu:.3} s = {:.2} coeur(s) | GPU moy {} % max {} % | VRAM max {} MiB | RAM residente {:+.0} Mo, engagement prive {:+.0} Mo",
        if wall > 0.0 { cpu / wall } else { 0.0 },
        num(g_avg),
        num(g_max),
        num(g_mem),
        after.resident - before.resident,
        after.private - before.private
    );
    (out, wall)
}

fn print_memory(label: &str) {
    let s = snap();
    println!(
        "MEMOIRE apres {label} | residente {:.0} Mo | engagement prive {:.0} Mo | allocations privees : {}",
        s.resident,
        s.private,
        fmt_allocs(&private_allocations())
    );
}

// ---- Audio ----

fn load_wav(path: &str) -> (Vec<f32>, u32) {
    let mut reader = hound::WavReader::open(path).unwrap_or_else(|e| panic!("WAV {path} illisible : {e}"));
    let rate = reader.spec().sample_rate;
    let samples: Vec<f32> = reader.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    (samples, rate)
}

/// Simule un micro à 48 kHz : interpolation linéaire ×3.
fn upsample3(x: &[f32]) -> Vec<f32> {
    let at = |i: usize| x[i.min(x.len() - 1)];
    (0..x.len() * 3)
        .map(|i| {
            let p = i as f32 / 3.0;
            let idx = p as usize;
            at(idx) + (at(idx + 1) - at(idx)) * (p - idx as f32)
        })
        .collect()
}

/// Rééchantillonneur linéaire avec état (même algorithme que celui de
/// l'application, module `audio`).
struct Downsampler {
    ratio: f64,
    pos: f64,
    tail: Vec<f32>,
    keep: usize,
}

impl Downsampler {
    fn new(from: u32, to: u32) -> Self {
        let ratio = from as f64 / to as f64;
        Self { ratio, pos: 0.0, tail: Vec::new(), keep: ratio.ceil().max(1.0) as usize }
    }

    fn push(&mut self, chunk: &[f32]) -> Vec<f32> {
        if chunk.is_empty() {
            return Vec::new();
        }
        let mut buf = Vec::with_capacity(self.tail.len() + chunk.len());
        buf.extend_from_slice(&self.tail);
        buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        let last = (buf.len() - 1) as f64;
        while self.pos < last {
            let idx = self.pos as usize;
            let a = buf[idx];
            let b = buf[idx + 1];
            out.push(a + (b - a) * (self.pos - idx as f64) as f32);
            self.pos += self.ratio;
        }
        if buf.len() > self.keep {
            let start = buf.len() - self.keep;
            self.tail = buf[start..].to_vec();
            self.pos -= start as f64;
        } else {
            self.tail = buf;
        }
        out
    }
}

// ---- Stream natif ----

struct StreamStats {
    feeds: usize,
    errors: usize,
    first_error: Option<String>,
    feed_ms: Vec<f64>,
    compute_s: f64,
    updates: usize,
    previews: Vec<String>,
    first_text_s: Option<f64>,
    loop_s: f64,
    finalize_s: f64,
    text: String,
    end_state: String,
    input_ms: i64,
    committed_ms: i64,
    buffered_ms: i64,
}

/// Nourrit un stream natif de tous les chunks, puis le conclut. `pace` =
/// cadence d'arrivée des chunks (rythme réel du micro) ; sans elle, l'audio
/// est poussé aussi vite que le modèle l'accepte.
fn run_stream(
    session: &mut Session,
    chunks: std::slice::Chunks<'_, f32>,
    pace: Option<Duration>,
    keep_previews: bool,
) -> StreamStats {
    let run = RunOptions { language: None, ..Default::default() };
    let mut stream = session.stream(&run, &StreamOptions::default()).expect("stream begin");
    let mut st = StreamStats {
        feeds: 0,
        errors: 0,
        first_error: None,
        feed_ms: Vec::new(),
        compute_s: 0.0,
        updates: 0,
        previews: Vec::new(),
        first_text_s: None,
        loop_s: 0.0,
        finalize_s: 0.0,
        text: String::new(),
        end_state: String::new(),
        input_ms: 0,
        committed_ms: 0,
        buffered_ms: 0,
    };
    let start = Instant::now();
    for (i, chunk) in chunks.enumerate() {
        if let Some(p) = pace {
            let due = start + p * (i as u32);
            if due > Instant::now() {
                std::thread::sleep(due - Instant::now());
            }
        }
        let t = Instant::now();
        match stream.feed(chunk) {
            Ok(u) => {
                if u.result_changed {
                    st.updates += 1;
                    let text = stream.text().display();
                    if !text.trim().is_empty() {
                        st.first_text_s.get_or_insert(u.input_received_ms as f64 / 1000.0);
                        if keep_previews && st.previews.last() != Some(&text) && st.previews.len() < 8 {
                            st.previews.push(text);
                        }
                    }
                }
            }
            Err(e) => {
                st.errors += 1;
                if st.first_error.is_none() {
                    st.first_error = Some(e.to_string());
                }
            }
        }
        let dt = t.elapsed().as_secs_f64();
        st.feed_ms.push(dt * 1000.0);
        st.compute_s += dt;
        st.feeds += 1;
    }
    st.loop_s = start.elapsed().as_secs_f64();
    let t = Instant::now();
    let fin = stream.finalize();
    st.finalize_s = t.elapsed().as_secs_f64();
    if let Ok(u) = &fin {
        st.input_ms = u.input_received_ms;
        st.committed_ms = u.audio_committed_ms;
        st.buffered_ms = u.buffered_ms;
    }
    if let Err(e) = &fin {
        st.first_error.get_or_insert_with(|| format!("finalize : {e}"));
    }
    st.text = stream.text().display();
    st.end_state = format!("{:?}", stream.state());
    st
}

fn print_stream(label: &str, audio_s: f64, mut st: StreamStats) {
    st.feed_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |q: f64| st.feed_ms.get(((st.feed_ms.len().max(1) - 1) as f64 * q) as usize).copied().unwrap_or(0.0);
    let err = match &st.first_error {
        Some(e) => format!(" | 1re erreur : {e}"),
        None => String::new(),
    };
    println!(
        "STREAM {label} | {} feeds | audio {audio_s:.2} s | boucle {:.2} s (retard {:+.2} s) | feed ms : mediane {:.1}, p95 {:.1}, max {:.1} | calcul {:.2} s | finalize {:.2} s | mises a jour {} | erreurs {}{}",
        st.feeds,
        st.loop_s,
        st.loop_s - audio_s,
        at(0.5),
        at(0.95),
        st.feed_ms.last().copied().unwrap_or(0.0),
        st.compute_s,
        st.finalize_s,
        st.updates,
        st.errors,
        err
    );
    println!(
        "   1er texte a {} s d'audio | recu {} ms, valide {} ms, en attente {} ms | etat final {}",
        num(st.first_text_s.unwrap_or(f64::NAN)),
        st.input_ms,
        st.committed_ms,
        st.buffered_ms,
        st.end_state
    );
    println!("   texte final : {:?}", st.text);
    if !st.previews.is_empty() {
        println!("   previsualisations : {:?}", st.previews);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage : stream_bench <modele> <wav 16 kHz mono>");
        std::process::exit(2);
    }
    let (samples, wav_rate) = load_wav(&args[2]);
    assert_eq!(wav_rate, 16000, "le WAV de test doit être en 16 kHz");
    let audio_s = samples.len() as f64 / 16000.0;
    touch_cuda_libs();
    // `cpu` en 3e argument force le CPU : comparaison directe avec le GPU.
    let on_cpu = args.get(3).map(|s| s == "cpu").unwrap_or(false);
    let options = ModelOptions {
        backend: if on_cpu { Backend::Cpu } else { Backend::Auto },
        ..Default::default()
    };

    let base = snap();
    let name = std::path::Path::new(&args[1])
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    println!("=== {name} | {} ===", if on_cpu { "CPU force" } else { "Auto (GPU si present)" });
    println!(
        "audio de test : {audio_s:.2} s | au départ : residente {:.0} Mo, engagement prive {:.0} Mo",
        base.resident, base.private
    );
    let (gpu, gpu_stop) = start_gpu_sampler();
    std::thread::sleep(Duration::from_millis(500));

    phase(&gpu, "init backends (contexte CUDA)", || {
        transcribe_cpp::init_backends_default().expect("init backends");
    });
    print_memory("init backends");

    let model = phase(&gpu, "chargement du modele", || {
        Model::load_with(&args[1], &options).expect("chargement du modele")
    })
    .0;
    print_memory("chargement du modele");
    let mut session = model.session().expect("session");
    let caps = model.capabilities().expect("capacites");
    println!(
        "modele : streaming natif {} | {} langues annoncees",
        caps.supports_streaming,
        caps.languages.len()
    );

    let run = RunOptions { language: None, ..Default::default() };
    let mut last_batch_s = 0.0;
    for i in 1..=3 {
        let (text, wall) = phase(&gpu, &format!("batch #{i}"), || {
            session.run(&samples, &run).expect("batch").text
        });
        last_batch_s = wall;
        println!("   texte : {}", text.trim());
    }
    println!(
        "BATCH : {audio_s:.2} s d'audio en {last_batch_s:.2} s = {:.1} x le temps reel",
        audio_s / last_batch_s
    );

    if caps.supports_streaming {
        // Ce que recevait le stream de l'application avant correction : le
        // flux brut d'un micro à 48 kHz, pris pour du 16 kHz.
        let raw48 = upsample3(&samples);
        let st = run_stream(&mut session, raw48.chunks(480), None, false);
        print_stream("48 kHz donne tel quel (avant correction)", audio_s, st);

        let mut ds = Downsampler::new(48000, 16000);
        let fixed: Vec<f32> = raw48.chunks(480).flat_map(|c| ds.push(c)).collect();
        let st = run_stream(&mut session, fixed.chunks(160), None, false);
        print_stream("48 kHz resample par chunks (apres correction)", audio_s, st);

        for chunk in [160usize, 480, 8960] {
            let st = run_stream(&mut session, samples.chunks(chunk), None, false);
            print_stream(&format!("chunks de {chunk} echantillons, sans cadence"), audio_s, st);
        }

        let st = run_stream(&mut session, samples.chunks(160), Some(Duration::from_millis(10)), true);
        print_stream("chunks de 160 echantillons au rythme reel du micro (10 ms)", audio_s, st);

        // Réutilisation de la même session après un stream conclu.
        let (text, _) = phase(&gpu, "batch apres un stream", || {
            session.run(&samples, &run).expect("batch apres stream").text
        });
        println!("   texte : {}", text.trim());
        let st = run_stream(&mut session, samples.chunks(480), None, false);
        print_stream("second stream sur la meme session", audio_s, st);
    }

    drop(session);
    drop(model);
    std::thread::sleep(Duration::from_millis(800));
    print_memory("liberation du modele");
    gpu_stop.store(true, Ordering::Relaxed);
}
