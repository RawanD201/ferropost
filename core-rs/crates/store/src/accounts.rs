//! The console's users, as administrators manage them.

use anyhow::Result;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};

use crate::sql::sql;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Account {
    pub id: i32,
    pub username: String,
    pub active: bool,
    /// Unix seconds; 0 for never.
    pub last_login: i32,
    /// Whether signing in asks for a second step.
    pub two_step: bool,
    #[serde(skip)]
    pub roles: Vec<String>,
}

const SELECT: &str = "SELECT a.account_id AS id, a.username, a.status = 1 AS active,
        a.last_login_time AS last_login,
        EXISTS (SELECT 1 FROM account_two_step t
                 WHERE t.account_id = a.account_id AND t.enabled = 1) AS two_step,
        ARRAY(SELECT r.role_name::text FROM account_role ar JOIN role r ON r.role_id = ar.role_id
               WHERE ar.account_id = a.account_id ORDER BY ar.id) AS roles
   FROM account a";

pub async fn list(pg: &PgPool) -> Result<Vec<Account>> {
    Ok(
        sqlx::query_as(sql!("{SELECT} ORDER BY a.account_id", SELECT))
            .fetch_all(pg)
            .await?,
    )
}

pub async fn get(pg: &PgPool, id: i32) -> Result<Option<Account>> {
    Ok(
        sqlx::query_as(sql!("{SELECT} WHERE a.account_id = $1", SELECT))
            .bind(id)
            .fetch_optional(pg)
            .await?,
    )
}

/// Makes `role` the account's only role.
async fn set_role(conn: &mut PgConnection, id: i32, role: &str, now: i32) -> Result<()> {
    sqlx::query(
        "INSERT INTO role (role_name, status, create_time, update_time) VALUES ($1, 1, $2, $2)
         ON CONFLICT (role_name) DO NOTHING",
    )
    .bind(role)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM account_role WHERE account_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO account_role (account_id, role_id, create_time)
         SELECT $1, role_id, $3 FROM role WHERE role_name = $2",
    )
    .bind(id)
    .bind(role)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// A new account; `None` when the name is taken, in any case.
pub async fn create(
    pg: &PgPool,
    username: &str,
    password_hash: &str,
    role: &str,
    now: i32,
) -> Result<Option<i32>> {
    let mut tx = pg.begin().await?;
    let id: Option<i32> = sqlx::query_scalar(
        "INSERT INTO account (username, password, email, status, create_time, update_time)
         SELECT $1, $2, '', 1, $3, $3
          WHERE NOT EXISTS (SELECT 1 FROM account WHERE LOWER(username) = LOWER($1))
         ON CONFLICT (username) DO NOTHING
         RETURNING account_id",
    )
    .bind(username)
    .bind(password_hash)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = id {
        set_role(&mut tx, id, role, now).await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// Changes an account; the password only when one is given.
pub async fn update(
    pg: &PgPool,
    id: i32,
    role: &str,
    active: bool,
    password_hash: Option<&str>,
    now: i32,
) -> Result<bool> {
    let mut tx = pg.begin().await?;
    let changed = sqlx::query(
        "UPDATE account SET status = $2, password = COALESCE($3, password), update_time = $4
          WHERE account_id = $1",
    )
    .bind(id)
    .bind(i32::from(active))
    .bind(password_hash)
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if changed {
        set_role(&mut tx, id, role, now).await?;
    }
    tx.commit().await?;
    Ok(changed)
}

/// Deletes an account with its roles and second step.
pub async fn delete(pg: &PgPool, id: i32) -> Result<bool> {
    Ok(sqlx::query("DELETE FROM account WHERE account_id = $1")
        .bind(id)
        .execute(pg)
        .await?
        .rows_affected()
        > 0)
}
