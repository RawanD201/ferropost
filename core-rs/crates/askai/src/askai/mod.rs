//! AskAI: AI providers and models (`suppliers`), brand projects
//! (`projects`, read from the brand's site by `crawl`, with images kept by
//! `media`) and chats designing email templates (`chat`).
//!
//! Everything is kept in files under `conf/`, in BillionMail's format, so
//! older installs keep their data. Nothing is sent to BillionMail's own
//! service (`cdn.billionmail.com`).

pub mod chat;
pub mod crawl;
pub mod fetch;
pub mod media;
pub mod openai;
pub mod projects;
pub mod suppliers;

/// Writes a private file (owner-only, through a temporary file), making
/// its folder owner-only too.
pub(crate) fn write_private(path: &std::path::Path, content: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    crate::fsio::write_atomic(path, content, 0o600)
}
