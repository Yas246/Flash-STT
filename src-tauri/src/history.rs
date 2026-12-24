//! Historique des dictées — SQLite (appdata/flashstt.db).
//! La recherche normalise accents et casse : "ca" trouve "ça".

use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Debug, serde::Serialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub text: String,
    pub created_at: String, // RFC3339 lisible
    pub duration_ms: u64,
    pub model: String,
}

pub fn normalize(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfkd()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub struct HistoryStore {
    conn: Mutex<Connection>,
}

impl HistoryStore {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(dir) = db_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                text TEXT NOT NULL,
                created_at TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                model TEXT NOT NULL DEFAULT ''
            )",
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn insert(&self, text: &str, duration_ms: u64, model: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let now = {
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            format_unix(t)
        };
        self.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO history (text, created_at, duration_ms, model) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![text, now, duration_ms as i64, model],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Liste les entrées, de la plus récente à la plus ancienne.
    /// `query` : recherche insensible aux accents et à la casse.
    pub fn list(&self, query: &str, limit: u32) -> Result<Vec<HistoryEntry>, String> {
        let conn = self.conn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut stmt = conn
            .prepare("SELECT id, text, created_at, duration_ms, model FROM history ORDER BY id DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let norm_q = normalize(query);
        let rows = stmt
            .query_map(rusqlite::params![limit], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    created_at: r.get(2)?,
                    duration_ms: r.get::<_, i64>(3)? as u64,
                    model: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let e = row.map_err(|e| e.to_string())?;
            if norm_q.is_empty() || normalize(&e.text).contains(&norm_q) {
                out.push(e);
            }
        }
        Ok(out)
    }

    pub fn delete(&self, id: i64) -> Result<(), String> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM history WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn clear(&self) -> Result<(), String> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM history", [])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Secondes UNIX → "AAAA-MM-JJ HH:MM" local approximatif (UTC+fixe du système).
fn format_unix(secs: u64) -> String {
    // Conversion locale simple : le timestamp lisible suffit à l'usage.
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    // Date depuis epoch 1970-01-01 (algorithme civil, valable jusqu'en 2099).
    let mut year = 1970i64;
    let mut d = days as i64;
    loop {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let len = if leap { 366 } else { 365 };
        if d < len { break; }
        d -= len;
        year += 1;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0usize;
    while d >= months[month] {
        d -= months[month];
        month += 1;
    }
    format!("{year:04}-{:02}-{:02} {h:02}:{m:02}", month + 1, d + 1)
}
