//! Template PNG cache keyed by `(PathBuf, modified_time, file_len)`.

use crate::image_io::{BgrImage, decode_png};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

struct Entry {
    mtime: SystemTime,
    len: u64,
    img: Arc<BgrImage>,
}

#[derive(Default)]
pub struct TemplateCache {
    entries: Mutex<HashMap<PathBuf, Entry>>,
}

impl TemplateCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load_png(&self, path: &Path) -> Result<Arc<BgrImage>, String> {
        let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let len = meta.len();

        {
            let guard = self.entries.lock().expect("template cache poisoned");
            if let Some(e) = guard.get(path)
                && e.mtime == mtime
                && e.len == len
            {
                return Ok(e.img.clone());
            }
        }

        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let decoded = Arc::new(decode_png(&bytes)?);

        let mut guard = self.entries.lock().expect("template cache poisoned");
        guard.insert(
            path.to_path_buf(),
            Entry {
                mtime,
                len,
                img: decoded.clone(),
            },
        );
        Ok(decoded)
    }

    pub fn load_dir(&self, dirs: &[&Path]) -> Vec<(String, BgrImage)> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for dir in dirs {
            let Ok(rd) = fs::read_dir(dir) else { continue };
            let mut files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                })
                .collect();
            files.sort();
            for p in files {
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !seen.insert(stem.to_string()) {
                    continue;
                }
                if let Ok(img) = self.load_png(&p) {
                    out.push((stem.to_string(), (*img).clone()));
                }
            }
        }
        out
    }

    pub fn clear(&self) {
        self.entries
            .lock()
            .expect("template cache poisoned")
            .clear();
    }
}
