//! Logger minimal : fichier appdata/logs/flashstt.log + console.
//! Niveau configurable à chaud via une statique atomique.

use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

static LEVEL: AtomicU8 = AtomicU8::new(2); // 0=off 1=error 2=warn 3=info 4=debug
static FILE: OnceLock<Mutex<std::fs::File>> = OnceLock::new();

fn level_num(level: log::Level) -> u8 {
    match level {
        log::Level::Error => 1,
        log::Level::Warn => 2,
        log::Level::Info => 3,
        log::Level::Debug => 4,
        log::Level::Trace => 5,
    }
}

pub fn init(log_path: &std::path::Path, level: log::LevelFilter) {
    LEVEL.store(match level {
        log::LevelFilter::Off => 0,
        log::LevelFilter::Error => 1,
        log::LevelFilter::Warn => 2,
        log::LevelFilter::Info => 3,
        log::LevelFilter::Debug => 4,
        log::LevelFilter::Trace => 5,
    }, Ordering::Relaxed);
    if let Some(dir) = log_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path);
    let _ = FILE.set(Mutex::new(file.unwrap_or_else(|_| {
        std::fs::File::create(std::env::temp_dir().join("flashstt.log")).unwrap()
    })));
    let _ = log::set_boxed_logger(Box::new(FileLogger));
    log::set_max_level(level);
}

pub fn set_level(level: log::LevelFilter) {
    let n = match level {
        log::LevelFilter::Off => 0,
        log::LevelFilter::Error => 1,
        log::LevelFilter::Warn => 2,
        log::LevelFilter::Info => 3,
        log::LevelFilter::Debug => 4,
        log::LevelFilter::Trace => 5,
    };
    LEVEL.store(n, Ordering::Relaxed);
    log::set_max_level(level);
}

struct FileLogger;

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        level_num(metadata.level()) <= LEVEL.load(Ordering::Relaxed)
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "[{}] [{}] {}\n",
            chrono_now(),
            record.level(),
            record.args()
        );
        print!("{line}");
        if let Some(f) = FILE.get() {
            if let Ok(mut f) = f.lock() {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }

    fn flush(&self) {
        if let Some(f) = FILE.get() {
            let _ = f.lock().map(|mut f| f.flush());
        }
    }
}

/// Horodatage local "HH:MM:SS" sans dépendance chrono.
fn chrono_now() -> String {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|t| t.as_secs())
        .unwrap_or(0);
    let rem = d % 86400;
    format!("{:02}:{:02}:{:02}", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// Dernières lignes du fichier de log (pour la visionneuse Avancé).
pub fn tail(log_path: &std::path::Path, lines: usize) -> Vec<String> {
    std::fs::read_to_string(log_path)
        .map(|content| {
            let v: Vec<&str> = content.lines().collect();
            let start = v.len().saturating_sub(lines);
            v[start..].iter().map(|s| s.to_string()).collect()
        })
        .unwrap_or_default()
}
