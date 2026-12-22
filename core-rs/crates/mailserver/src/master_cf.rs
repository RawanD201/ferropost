//! Edits of Postfix's `master.cf`. Relays and dedicated IPs each keep a
//! block in it, so both take one lock: two edits of the same text at once
//! would lose one block.

use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result};

use crate::postfix::write_if_changed;

static MASTER_CF: Mutex<()> = Mutex::new(());

/// Applies `change` and writes the result when it differs. Blocking: call
/// it from blocking code.
pub fn edit(path: &Path, change: impl FnOnce(&str) -> String) -> Result<bool> {
    let _one = MASTER_CF.lock().unwrap_or_else(|e| e.into_inner());
    let current =
        std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    write_if_changed(path, &change(&current), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_edits_keep_each_other() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("master.cf");
        assert!(edit(&path, str::to_owned).is_err(), "never made here");
        std::fs::write(&path, "").expect("seed");
        std::thread::scope(|scope| {
            for n in 0..8 {
                let path = &path;
                scope.spawn(move || edit(path, |c| format!("{c}service{n}\n")).expect("edit"));
            }
        });
        let content = std::fs::read_to_string(&path).expect("read");
        assert_eq!(content.lines().count(), 8, "{content}");
    }
}
