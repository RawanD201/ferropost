//! Writing copied messages into a mailbox's maildir.

use std::collections::HashSet;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use ferropost_domain::mail_copy::{Marks, file_name, id_of};

use crate::maildir::chown;

/// A message to write.
pub struct Message {
    pub id: String,
    /// Unix seconds; the time programs show.
    pub received: i64,
    pub marks: Marks,
    pub data: Vec<u8>,
}

/// Creates a folder that is missing and returns its path and whether it is
/// new. The maildir itself has to exist: after its mailbox was deleted,
/// nothing may bring it back.
pub fn open_folder(maildir: &Path, name: &str) -> io::Result<(PathBuf, bool)> {
    let folder = if name.is_empty() {
        maildir.to_owned()
    } else {
        maildir.join(name)
    };
    let new = !name.is_empty() && make_dir(&folder)?;
    if new {
        // Tells Dovecot that this is a folder of a mailbox.
        let mark = folder.join("maildirfolder");
        File::create(&mark)?;
        chown(&mark);
    }
    for sub in ["tmp", "new", "cur"] {
        make_dir(&folder.join(sub))?;
    }
    Ok((folder, new))
}

/// Creates a directory in one that exists; whether it is new. A link in its
/// place is refused: the core may write where Dovecot must not.
fn make_dir(path: &Path) -> io::Result<bool> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {
            chown(path);
            Ok(true)
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if std::fs::symlink_metadata(path)?.is_dir() {
                Ok(false)
            } else {
                Err(err)
            }
        }
        Err(err) => Err(err),
    }
}

/// The IDs of the messages in a folder.
pub fn ids(folder: &Path) -> io::Result<HashSet<String>> {
    let mut found = HashSet::new();
    for sub in ["new", "cur"] {
        for entry in std::fs::read_dir(folder.join(sub))? {
            if let Some(name) = entry?.file_name().to_str() {
                found.insert(id_of(name).to_owned());
            }
        }
    }
    Ok(found)
}

/// Writes a message, whole or not at all.
pub fn write(folder: &Path, message: &Message) -> io::Result<()> {
    let tmp = folder.join("tmp").join(&message.id);
    let written = write_file(&tmp, message).and_then(|()| {
        let name = file_name(&message.id, message.data.len(), message.marks);
        std::fs::rename(&tmp, folder.join("cur").join(name))
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn write_file(tmp: &Path, message: &Message) -> io::Result<()> {
    // One left by a copy that was cut off.
    match std::fs::remove_file(tmp) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(tmp)?;
    file.write_all(&message.data)?;
    let received = u64::try_from(message.received).unwrap_or(0);
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(received))?;
    chown(tmp);
    Ok(())
}
