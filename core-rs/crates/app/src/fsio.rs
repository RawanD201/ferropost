//! Writing files other processes read while they change.

use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::body::{Body, Bytes};
use tokio::io::AsyncReadExt;

/// Gives every write its own temporary file: two writers of one path must
/// not share one.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Writes `content` to a temporary file next to `path` with `mode`, then
/// renames it over `path`, so readers see the old or the new file, never
/// half of one, and a secret is never readable by others in between.
pub fn write_atomic(path: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}.{write}.tmp", std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(mode)
            .open(&tmp)?;
        // `mode` is masked by the umask on creation; set it exactly.
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.write_all(content)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

const CHUNK: u64 = 64 * 1024;

/// A file as a response body, with its length. It is read as the client
/// takes it: one HTTP/2 connection may ask for hundreds of files and then
/// read none of them, which must not hold them all in memory.
pub async fn body(path: &Path) -> io::Result<(u64, Body)> {
    let file = tokio::fs::File::open(path).await?;
    let meta = file.metadata().await?;
    if !meta.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let len = meta.len();
    let chunks = futures_util::stream::try_unfold((file, len), |(mut file, left)| async move {
        if left == 0 {
            return Ok::<_, io::Error>(None);
        }
        let mut chunk = Vec::new();
        let read = (&mut file)
            .take(left.min(CHUNK))
            .read_to_end(&mut chunk)
            .await?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Some((Bytes::from(chunk), (file, left - read as u64))))
    });
    Ok((len, Body::from_stream(chunks)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn file_bodies_arrive_whole() {
        let dir = tempfile::tempdir().expect("dir");
        for size in [0usize, 5, 200_000] {
            let content: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let path = dir.path().join("file");
            std::fs::write(&path, &content).expect("write");
            let (len, body) = body(&path).await.expect("open");
            assert_eq!(len, size as u64);
            let read = axum::body::to_bytes(body, usize::MAX).await.expect("read");
            assert!(read == content);
        }
        assert!(body(dir.path()).await.is_err(), "a folder");
    }

    #[test]
    fn replaces_with_mode() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("key.pem");
        std::fs::write(&path, "old").expect("old");
        write_atomic(&path, b"new", 0o600).expect("write");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("ls").count(),
            1,
            "no temp left"
        );
    }

    #[test]
    fn parallel_writers_leave_one_whole_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("map");
        std::thread::scope(|scope| {
            for byte in b'a'..=b'h' {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(path, &[byte; 5000], 0o600).expect("write");
                    }
                });
            }
        });
        let content = std::fs::read(&path).expect("read");
        assert_eq!(content.len(), 5000);
        assert!(content.iter().all(|b| *b == content[0]));
    }
}
