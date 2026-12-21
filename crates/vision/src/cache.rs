//! Template PNG cache keyed by `(PathBuf, modified_time, file_len)` plus zero-copy directory snapshots.

use crate::image_io::{BgrImage, decode_png};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const DIR_SNAPSHOT_TTL: Duration = Duration::from_millis(500);

struct Entry {
    mtime: SystemTime,
    len: u64,
    img: Arc<BgrImage>,
}

struct DirSnapshot {
    checked_at: Instant,
    dir_mtimes: Vec<Option<SystemTime>>,
    items: Arc<[(String, Arc<BgrImage>)]>,
}

#[derive(Default)]
pub struct TemplateCache {
    entries: Mutex<HashMap<PathBuf, Entry>>,
    dir_snapshots: Mutex<Vec<(Vec<PathBuf>, DirSnapshot)>>,
}

fn dirs_match(key: &[PathBuf], dirs: &[&Path]) -> bool {
    key.len() == dirs.len() && key.iter().zip(dirs).all(|(k, d)| k.as_path() == *d)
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
                return Ok(Arc::clone(&e.img));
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
                img: Arc::clone(&decoded),
            },
        );
        Ok(decoded)
    }

    /// Zero-copy directory load returning shared `Arc` slice.
    /// Reuses cached snapshot within `500 ms` with 0 syscalls and 0 allocations.
    #[must_use]
    pub fn load_dir_shared(&self, dirs: &[&Path]) -> Arc<[(String, Arc<BgrImage>)]> {
        {
            let guard = self
                .dir_snapshots
                .lock()
                .expect("dir snapshot mutex poisoned");
            if let Some((_, snap)) = guard.iter().find(|(k, _)| dirs_match(k, dirs))
                && snap.checked_at.elapsed() < DIR_SNAPSHOT_TTL
            {
                return Arc::clone(&snap.items);
            }
        }

        let cur_mtimes: Vec<Option<SystemTime>> = dirs
            .iter()
            .map(|d| fs::metadata(d).and_then(|m| m.modified()).ok())
            .collect();

        {
            let mut guard = self
                .dir_snapshots
                .lock()
                .expect("dir snapshot mutex poisoned");
            if let Some((_, snap)) = guard.iter_mut().find(|(k, _)| dirs_match(k, dirs))
                && snap.dir_mtimes == cur_mtimes
            {
                snap.checked_at = Instant::now();
                return Arc::clone(&snap.items);
            }
        }

        let mut seen = HashSet::new();
        let mut live_paths = HashSet::new();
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
                live_paths.insert(p.clone());
                if !seen.insert(stem.to_string()) {
                    continue;
                }
                if let Ok(img) = self.load_png(&p) {
                    out.push((stem.to_string(), img));
                }
            }
        }

        // Prune deleted files from rescanned directories.
        {
            let mut guard = self.entries.lock().expect("template cache poisoned");
            guard.retain(|p, _| {
                let in_scanned_dir = p.parent().is_some_and(|par| dirs.contains(&par));
                !in_scanned_dir || live_paths.contains(p)
            });
        }

        let items: Arc<[(String, Arc<BgrImage>)]> = out.into();
        let mut guard = self
            .dir_snapshots
            .lock()
            .expect("dir snapshot mutex poisoned");
        let snap = DirSnapshot {
            checked_at: Instant::now(),
            dir_mtimes: cur_mtimes,
            items: Arc::clone(&items),
        };
        if let Some((_, existing)) = guard.iter_mut().find(|(k, _)| dirs_match(k, dirs)) {
            *existing = snap;
        } else {
            let key: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
            guard.push((key, snap));
        }
        items
    }

    pub fn invalidate_path(&self, path: &Path) {
        self.entries
            .lock()
            .expect("template cache poisoned")
            .remove(path);
        self.dir_snapshots
            .lock()
            .expect("dir snapshot mutex poisoned")
            .clear();
    }

    pub fn load_dir(&self, dirs: &[&Path]) -> Vec<(String, BgrImage)> {
        self.load_dir_shared(dirs)
            .iter()
            .map(|(name, img)| (name.clone(), (**img).clone()))
            .collect()
    }

    pub fn clear(&self) {
        self.entries
            .lock()
            .expect("template cache poisoned")
            .clear();
        self.dir_snapshots
            .lock()
            .expect("dir snapshot mutex poisoned")
            .clear();
    }
}
