use anyhow::{Context, Result};
use std::fs;
use std::io::Write;
use std::path::Path;

/// Computes a fast, deterministic 64-bit FNV-1a hash for change detection.
/// Used to avoid redundant disk writes when content has not changed.
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Atomically writes `bytes` to `path` via a sibling temporary file and rename.
/// Creates parent directories if they do not exist.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("target path must have a parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create directory {}", parent.display()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("notepad");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));

    {
        let mut file = fs::File::create(&tmp_path)
            .with_context(|| format!("failed to create temp file {}", tmp_path.display()))?;
        file.write_all(bytes)
            .with_context(|| format!("failed to write temp file {}", tmp_path.display()))?;
        file.sync_all()
            .with_context(|| format!("failed to sync temp file {}", tmp_path.display()))?;
    }

    fs::rename(&tmp_path, path).with_context(|| {
        let _ = fs::remove_file(&tmp_path);
        format!(
            "failed to rename {} to {}",
            tmp_path.display(),
            path.display()
        )
    })?;

    Ok(())
}

/// Atomically writes `bytes` to `path` only if the file does not exist or its
/// contents differ from `bytes`. Returns `true` if a disk write occurred.
pub fn atomic_write_if_changed(path: &Path, bytes: &[u8]) -> Result<bool> {
    if let Ok(existing) = fs::read(path)
        && existing == bytes
    {
        return Ok(false);
    }
    atomic_write(path, bytes)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("notepad_test_{name}_{nanos}"))
    }

    #[test]
    fn atomic_write_skips_unchanged_content() {
        let dir = temp_dir("atomic");
        let target = dir.join("sample.txt");

        assert!(atomic_write_if_changed(&target, b"hello world").unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"hello world");

        // Second write with identical content must skip writing.
        assert!(!atomic_write_if_changed(&target, b"hello world").unwrap());

        // Different content triggers write.
        assert!(atomic_write_if_changed(&target, b"hello notepad").unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"hello notepad");

        let _ = fs::remove_dir_all(&dir);
    }
}
