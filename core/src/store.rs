use anyhow::{ensure, Result};
use serde::Serialize;
use serde_json::Value;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode},
    SqlitePool,
};
use std::path::Path;

#[derive(Serialize)]
pub struct Snapshot {
    pub revision: i64,
    pub data: Value,
}

pub async fn open(path: &Path) -> Result<SqlitePool> {
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal),
    )
    .await?;
    // Keep the migration available inside installed builds.
    let mut tx = pool.begin().await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY)")
        .execute(&mut *tx)
        .await?;
    let migrated: Option<i64> =
        sqlx::query_scalar("SELECT version FROM schema_migrations WHERE version = 1")
            .fetch_optional(&mut *tx)
            .await?;
    if migrated.is_none() {
        sqlx::query(include_str!("../migrations/001_workspace.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations VALUES (1)")
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(include_str!("../migrations/002_project_access.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO schema_migrations VALUES (2)")
        .execute(&mut *tx)
        .await?;
    sqlx::query(include_str!("../migrations/003_analytics_warp.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO schema_migrations VALUES (3)")
        .execute(&mut *tx)
        .await?;
    let migrated_mullvad: Option<i64> =
        sqlx::query_scalar("SELECT version FROM schema_migrations WHERE version = 4")
            .fetch_optional(&mut *tx)
            .await?;
    if migrated_mullvad.is_none() {
        sqlx::query(include_str!("../migrations/004_egress_mullvad.sql"))
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations VALUES (4)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(pool)
}

pub async fn load(pool: &SqlitePool) -> Result<Snapshot> {
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT revision, payload FROM workspace WHERE id = 1")
            .fetch_optional(pool)
            .await?;
    match row {
        Some((revision, payload)) => Ok(Snapshot {
            revision,
            data: serde_json::from_str(&payload)?,
        }),
        None => Ok(Snapshot {
            revision: 0,
            data: Value::Null,
        }),
    }
}

pub async fn save(pool: &SqlitePool, revision: i64, data: Value) -> Result<i64> {
    let payload = serde_json::to_string(&data)?;
    ensure!(
        data.is_object() && payload.len() <= 64 * 1024 * 1024,
        "Workspace data exceeds the storage limit"
    );
    let result = sqlx::query(
        "INSERT INTO workspace SELECT 1, 1, ? WHERE ? = 0 OR EXISTS (SELECT 1 FROM workspace WHERE id = 1)
         ON CONFLICT(id) DO UPDATE SET revision = revision + 1, payload = excluded.payload WHERE revision = ?"
    ).bind(payload).bind(revision).bind(revision).execute(pool).await?;
    ensure!(
        result.rows_affected() == 1,
        "Workspace changed in another window. Restart to load the latest data."
    );
    Ok(revision + 1)
}

pub async fn authorize_project(pool: &SqlitePool, path: &str) -> Result<()> {
    sqlx::query("INSERT OR IGNORE INTO project_access VALUES (?)")
        .bind(path)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn project_authorized(pool: &SqlitePool, path: &str) -> Result<bool> {
    let allowed: Option<String> =
        sqlx::query_scalar("SELECT path FROM project_access WHERE path = ?")
            .bind(path)
            .fetch_optional(pool)
            .await?;
    Ok(allowed.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn state_survives_reopen_and_stale_writes_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.sqlite3");
        let pool = open(&path).await.unwrap();
        let data = serde_json::json!({"chats": [{"title": "Refactor"}]});
        assert_eq!(save(&pool, 0, data.clone()).await.unwrap(), 1);
        assert!(save(&pool, 0, serde_json::json!({})).await.is_err());
        authorize_project(&pool, "/example").await.unwrap();
        pool.close().await;
        let reopened = open(&path).await.unwrap();
        let snapshot = load(&reopened).await.unwrap();
        assert_eq!(snapshot.data, data);
        assert_eq!(snapshot.revision, 1);
        assert!(project_authorized(&reopened, "/example").await.unwrap());
        assert!(!project_authorized(&reopened, "/other").await.unwrap());
    }
}
