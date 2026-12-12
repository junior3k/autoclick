//! Atomic file writes (`write` to sibling `.tmp` + `flush/sync` + `rename`).

use serde_json::Value;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("autoclick"),
        std::process::id()
    );
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.flush()?;
        let _ = f.sync_all();
    }
    if let Err(err) = fs::rename(&tmp, path) {
        // On Windows, rename over an existing file can occasionally hit transient sharing locks.
        let _ = fs::remove_file(&tmp);
        if err.kind() == io::ErrorKind::AlreadyExists
            || err.kind() == io::ErrorKind::PermissionDenied
        {
            fs::write(path, data)?;
        } else {
            return Err(err);
        }
    }
    Ok(())
}

pub fn write_atomic_json(path: &Path, val: &Value) -> io::Result<()> {
    let text = serde_json::to_string_pretty(val).map_err(io::Error::other)?;
    write_atomic_bytes(path, text.as_bytes())
}

#[must_use]
pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}
