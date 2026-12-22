//! Reader for the shared `.env` file.
//!
//! docker-compose, `ferropost.sh` and the settings UI all read and write this
//! file, so it stays the source of truth for runtime settings such as
//! `SafePath` and `IP_WHITELIST_ENABLE`. It is reloaded only when its
//! modification time changes.

use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

/// How often the file's mtime is checked at most.
const RECHECK_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct EnvFile {
    path: PathBuf,
    state: RwLock<State>,
    /// Serialises [`EnvFile::update`]'s read-modify-write.
    writing: Mutex<()>,
}

#[derive(Debug)]
struct State {
    values: Arc<HashMap<String, String>>,
    mtime: Option<SystemTime>,
    checked_at: Instant,
}

impl EnvFile {
    /// Loads the file. A missing file yields an empty set, so the process can
    /// still start outside the container.
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (values, mtime) = match read(&path) {
            Ok((values, mtime)) => (values, Some(mtime)),
            Err(err) => {
                tracing::warn!(path = %path.display(), %err, "env file not read; using empty settings");
                (HashMap::new(), None)
            }
        };
        Self {
            path,
            state: RwLock::new(State {
                values: Arc::new(values),
                mtime,
                checked_at: Instant::now(),
            }),
            writing: Mutex::new(()),
        }
    }

    pub fn from_map(values: HashMap<String, String>) -> Self {
        Self {
            path: PathBuf::new(),
            state: RwLock::new(State {
                values: Arc::new(values),
                mtime: None,
                checked_at: Instant::now(),
            }),
            writing: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns a value, or `None` when the key is absent or empty.
    pub fn get(&self, key: &str) -> Option<String> {
        self.snapshot().get(key).filter(|v| !v.is_empty()).cloned()
    }

    /// Interprets `1`/`true` (any case) as enabled.
    pub fn flag(&self, key: &str) -> bool {
        self.get(key)
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    /// Sets keys, rewriting the file: the first line of each key is replaced,
    /// other lines and comments are kept, new keys are appended. Written in
    /// place, since the file may be a single bind-mounted file that cannot be
    /// replaced by a rename. Values with line breaks are refused (they could
    /// add other settings).
    pub fn update(&self, changes: &[(&str, &str)]) -> std::io::Result<()> {
        if changes
            .iter()
            .any(|(k, v)| k.is_empty() || k.contains(['=', '\n', '\r']) || v.contains(['\n', '\r']))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "settings cannot contain line breaks",
            ));
        }
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        if self.path.as_os_str().is_empty() {
            let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
            let mut values = (*state.values).clone();
            for (k, v) in changes {
                values.insert((*k).to_owned(), (*v).to_owned());
            }
            state.values = Arc::new(values);
            return Ok(());
        }
        // An unreadable file must not be replaced by the changes alone.
        let content = match std::fs::read_to_string(&self.path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(err),
        };
        // Held while writing, so no reload sees the file half written.
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        overwrite(&self.path, rewrite(&content, changes).as_bytes())?;
        let (values, mtime) = read(&self.path)?;
        state.values = Arc::new(values);
        state.mtime = Some(mtime);
        state.checked_at = Instant::now();
        Ok(())
    }

    fn snapshot(&self) -> Arc<HashMap<String, String>> {
        if let Some(values) = self.fresh_values() {
            return values;
        }
        self.reload_if_changed()
    }

    fn fresh_values(&self) -> Option<Arc<HashMap<String, String>>> {
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        (self.path.as_os_str().is_empty() || state.checked_at.elapsed() < RECHECK_INTERVAL)
            .then(|| state.values.clone())
    }

    fn reload_if_changed(&self) -> Arc<HashMap<String, String>> {
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        state.checked_at = Instant::now();
        let mtime = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok();
        if mtime != state.mtime {
            match read(&self.path) {
                Ok((values, mtime)) => {
                    state.values = Arc::new(values);
                    state.mtime = Some(mtime);
                    tracing::debug!(path = %self.path.display(), "env file reloaded");
                }
                // The last settings stay: empty ones would switch the IP
                // whitelist and the safe entrance off.
                Err(err) => {
                    tracing::warn!(path = %self.path.display(), %err, "env file not read; keeping the last settings");
                }
            }
        }
        state.values.clone()
    }
}

fn read(path: &Path) -> std::io::Result<(HashMap<String, String>, SystemTime)> {
    // The time first: a change made while reading is then read again.
    let mtime = std::fs::metadata(path)?.modified()?;
    Ok((parse(&std::fs::read_to_string(path)?), mtime))
}

/// Replaces the file's content in place without emptying it first: with a
/// full disk the settings, passwords included, would be gone. The room a
/// longer content needs is taken before anything is overwritten.
fn overwrite(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let old = file.seek(SeekFrom::End(0))?;
    let new = content.len() as u64;
    if new > old {
        // Blank lines, which mean nothing should this be cut short.
        let blank = vec![b'\n'; (new - old) as usize];
        if let Err(err) = file.write_all(&blank).and_then(|()| file.sync_all()) {
            let _ = file.set_len(old);
            return Err(err);
        }
    }
    file.rewind()?;
    file.write_all(content)?;
    file.set_len(new)?;
    file.sync_all()
}

/// The file with `changes` applied (see [`EnvFile::update`]).
pub fn rewrite(content: &str, changes: &[(&str, &str)]) -> String {
    let mut pending: Vec<(&str, &str)> = changes.to_vec();
    let mut out: Vec<String> = Vec::new();
    for line in content.lines() {
        let key = line.trim().split_once('=').map(|(k, _)| k.trim());
        let replaced = key
            .filter(|_| !line.trim_start().starts_with('#'))
            .and_then(|k| pending.iter().position(|(c, _)| *c == k));
        match replaced {
            Some(i) => {
                let (k, v) = pending.remove(i);
                out.push(format!("{k}={v}"));
            }
            None => out.push(line.to_owned()),
        }
    }
    out.extend(pending.into_iter().map(|(k, v)| format!("{k}={v}")));
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Parses `KEY=VALUE` lines. Blank lines and `#` comments are skipped, keys
/// and values are trimmed and the first occurrence of a key wins.
pub fn parse(content: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in content.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            values
                .entry(key.trim().to_owned())
                .or_insert_with(|| value.trim().to_owned());
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_replaces_the_first_line_of_a_key_and_appends_new_ones() {
        let content = "# comment\nA=1\nB = 2\nA=dup\n";
        assert_eq!(
            rewrite(content, &[("A", "9"), ("C", "3")]),
            "# comment\nA=9\nB = 2\nA=dup\nC=3\n"
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".env");
        std::fs::write(&path, content).expect("write");
        let env = EnvFile::load(&path);
        env.update(&[("B", "5")]).expect("update");
        assert_eq!(env.get("B").as_deref(), Some("5"));
        assert!(env.update(&[("B", "x\nEVIL=1")]).is_err());
    }

    #[test]
    fn overwrite_grows_and_shrinks_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".env");
        for content in ["A=1\n", "A=1\nB=a longer one\n", "B=2\n", ""] {
            overwrite(&path, content.as_bytes()).expect("write");
            assert_eq!(std::fs::read_to_string(&path).expect("read"), content);
        }
    }

    #[test]
    fn parse_trims_and_keeps_the_first_occurrence() {
        let values = parse("# comment\n\nDBPASS = secret \nSafePath=/abc\nDBPASS=second\nBROKEN\n");
        assert_eq!(values.get("DBPASS").map(String::as_str), Some("secret"));
        assert_eq!(values.get("SafePath").map(String::as_str), Some("/abc"));
        assert!(!values.contains_key("BROKEN"));
    }

    #[test]
    fn flags() {
        let env = EnvFile::from_map(HashMap::from([
            ("A".into(), "true".into()),
            ("B".into(), "1".into()),
            ("C".into(), "false".into()),
            ("D".into(), "".into()),
        ]));
        assert!(env.flag("A"));
        assert!(env.flag("B"));
        assert!(!env.flag("C"));
        assert!(!env.flag("D"));
        assert!(!env.flag("MISSING"));
        assert_eq!(env.get("D"), None);
    }

    #[test]
    fn unreadable_file_changes_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".env");
        std::fs::write(&path, "IP_WHITELIST_ENABLE=true\n").expect("write");
        let env = EnvFile::load(&path);
        let expire = || {
            env.state.write().expect("lock").checked_at = Instant::now() - RECHECK_INTERVAL;
        };

        std::fs::remove_file(&path).expect("remove");
        expire();
        assert!(env.flag("IP_WHITELIST_ENABLE"), "missing");

        let broken = b"IP_WHITELIST_ENABLE=true\n# caf\xe9\n";
        std::fs::write(&path, broken).expect("write");
        expire();
        assert!(env.flag("IP_WHITELIST_ENABLE"), "not UTF-8");
        assert!(env.update(&[("A", "1")]).is_err());
        assert_eq!(std::fs::read(&path).expect("read"), broken);
    }

    #[test]
    fn reloads_after_modification() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(".env");
        std::fs::write(&path, "SafePath=one\n").expect("write");
        let env = EnvFile::load(&path);
        assert_eq!(env.get("SafePath").as_deref(), Some("one"));

        // Make sure the mtime moves even on coarse filesystems.
        std::thread::sleep(Duration::from_millis(20));
        let mut file = std::fs::File::create(&path).expect("create");
        writeln!(file, "SafePath=two").expect("write");
        drop(file);
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("touch");

        env.state.write().expect("lock").checked_at = Instant::now() - RECHECK_INTERVAL;
        assert_eq!(env.get("SafePath").as_deref(), Some("two"));
    }
}
