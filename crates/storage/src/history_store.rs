//! Session history JSONL store (`historico/sessoes.jsonl`).

use autoclick_domain::history::SessionRecord;
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, BufRead as _, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

pub const HISTORY_DIR: &str = "historico";
pub const HISTORY_FILE: &str = "sessoes.jsonl";

struct CachedSessions {
    path: PathBuf,
    len: u64,
    mtime: SystemTime,
    rows: Arc<Vec<Map<String, Value>>>,
}

static SESSIONS_CACHE: LazyLock<Mutex<Option<CachedSessions>>> =
    LazyLock::new(|| Mutex::new(None));

#[must_use]
pub fn history_file_path(base: &Path) -> PathBuf {
    base.join(HISTORY_DIR).join(HISTORY_FILE)
}

pub fn append_session(file: &Path, record: &SessionRecord) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let line = serde_json::to_string(&record.to_json_value()).unwrap_or_default();
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    writeln!(f, "{line}")?;
    if let Ok(mut g) = SESSIONS_CACHE.lock() {
        *g = None;
    }
    Ok(())
}

#[must_use]
pub fn read_sessions_shared(file: &Path) -> Arc<Vec<Map<String, Value>>> {
    let Ok(meta) = fs::metadata(file) else {
        return Arc::new(Vec::new());
    };
    let len = meta.len();
    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    if let Ok(g) = SESSIONS_CACHE.lock()
        && let Some(ref cached) = *g
        && cached.path == file
        && cached.len == len
        && cached.mtime == mtime
    {
        return Arc::clone(&cached.rows);
    }

    let Ok(f) = fs::File::open(file) else {
        return Arc::new(Vec::new());
    };
    let reader = BufReader::new(f);
    let mut out = Vec::new();
    for line in reader.lines().map_while(Result::ok) {
        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&line) {
            out.push(m);
        }
    }
    let rows = Arc::new(out);
    if let Ok(mut g) = SESSIONS_CACHE.lock() {
        *g = Some(CachedSessions {
            path: file.to_path_buf(),
            len,
            mtime,
            rows: Arc::clone(&rows),
        });
    }
    rows
}

#[must_use]
pub fn read_sessions(file: &Path) -> Vec<Map<String, Value>> {
    (*read_sessions_shared(file)).clone()
}

pub fn clear_history(file: &Path) -> io::Result<()> {
    if let Ok(mut g) = SESSIONS_CACHE.lock() {
        *g = None;
    }
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
