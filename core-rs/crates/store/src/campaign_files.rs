//! The files a campaign's mails carry (`campaign_attachments`).

use anyhow::Result;
use ferropost_domain::send_api::Attachment;
use sqlx::{PgConnection, PgPool};

/// A stored file, without its content.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct FileInfo {
    pub id: i64,
    pub filename: String,
    pub size: i64,
}

pub async fn list(pg: &PgPool, task_id: i32) -> Result<Vec<FileInfo>> {
    Ok(sqlx::query_as(
        "SELECT id, filename, octet_length(data)::bigint AS size
           FROM campaign_attachments WHERE task_id = $1 ORDER BY id",
    )
    .bind(task_id)
    .fetch_all(pg)
    .await?)
}

/// A campaign's files, to send.
pub async fn load(pg: &PgPool, task_id: i32) -> Result<Vec<Attachment>> {
    let rows: Vec<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT filename, content_type, data FROM campaign_attachments
          WHERE task_id = $1 ORDER BY id",
    )
    .bind(task_id)
    .fetch_all(pg)
    .await?;
    Ok(rows.into_iter().map(attachment).collect())
}

/// One file of any campaign: a copied campaign takes over the original's.
pub async fn get(pg: &PgPool, id: i64) -> Result<Option<Attachment>> {
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT filename, content_type, data FROM campaign_attachments WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pg)
    .await?;
    Ok(row.map(attachment))
}

fn attachment((filename, content_type, data): (String, String, Vec<u8>)) -> Attachment {
    Attachment {
        filename,
        content_type,
        data,
    }
}

/// Replaces a campaign's files.
pub(crate) async fn replace(
    conn: &mut PgConnection,
    task_id: i32,
    files: &[Attachment],
) -> Result<()> {
    sqlx::query("DELETE FROM campaign_attachments WHERE task_id = $1")
        .bind(task_id)
        .execute(&mut *conn)
        .await?;
    for file in files {
        sqlx::query(
            "INSERT INTO campaign_attachments (task_id, filename, content_type, data)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(task_id)
        .bind(&file.filename)
        .bind(&file.content_type)
        .bind(&file.data)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
