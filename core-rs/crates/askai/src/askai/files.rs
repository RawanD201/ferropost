//! The JSON files AskAI keeps its data in.

use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A file to be changed and written back; `None` when there is none yet. An
/// unreadable one is an error, so that saving does not replace what it holds
/// with defaults.
pub fn read_for_edit<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let raw = match std::fs::read(path) {
        Ok(raw) => raw,
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(err) => return Err(err).with_context(|| format!("read {}", path.display())),
    };
    serde_json::from_slice(&raw)
        .map(Some)
        .with_context(|| format!("read {}", path.display()))
}

/// A file to show or use; an unreadable one is logged and counts as missing.
pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    read_for_edit(path).unwrap_or_else(|err| {
        tracing::warn!(error = %format!("{err:#}"), "AskAI file not used");
        None
    })
}

/// Writes a file, making its folder.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    crate::fsio::write_atomic(path, &serde_json::to_vec_pretty(value)?, 0o644)
        .with_context(|| format!("write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_not_taken_for_a_missing_one() {
        let dir = std::env::temp_dir().join(format!("ferropost-askai-{}", uuid::Uuid::now_v7()));
        let path = dir.join("models.json");
        assert_eq!(read_for_edit::<Vec<i32>>(&path).expect("missing"), None);
        write(&path, &vec![1, 2]).expect("write");
        assert_eq!(
            read_for_edit::<Vec<i32>>(&path).expect("read"),
            Some(vec![1, 2])
        );
        std::fs::write(&path, "[1, 2,").expect("break it");
        assert!(read_for_edit::<Vec<i32>>(&path).is_err());
        assert_eq!(read::<Vec<i32>>(&path), None);
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
