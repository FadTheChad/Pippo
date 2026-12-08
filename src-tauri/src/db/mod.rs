//! SQLite persistence.

pub mod models;
pub mod repo;

use crate::error::AppResult;
use std::path::Path;
use tauri::AppHandle;
use toasty::Db;

const DB_FILE: &str = "pippo.db";

pub async fn init(app: &AppHandle) -> AppResult<Db> {
    let dir = crate::app_data_dir(app)?;
    tokio::fs::create_dir_all(&dir).await?;
    open(&dir.join(DB_FILE)).await
}

async fn open(path: &Path) -> AppResult<Db> {
    open_url(&format!("sqlite://{}", path.display())).await
}

async fn connect(url: &str) -> AppResult<Db> {
    Ok(Db::builder()
        .models(toasty::models!(
            models::Provider,
            models::AppSetting,
            models::Conversation,
            models::Message,
            models::Book,
            models::BookSection,
            models::Note
        ))
        .connect(url)
        .await?)
}

pub(crate) async fn open_url(url: &str) -> AppResult<Db> {
    let db = connect(url).await?;
    MIGRATIONS.apply(&db).await?;
    Ok(db)
}

static MIGRATIONS: toasty::migration::MigrationSet = toasty::embed_migrations!();

#[cfg(test)]
mod tests {
    use super::*;
    use toasty::stmt::Value;

    #[test]
    fn migrations_use_lf() {
        for file in MIGRATIONS.migrations() {
            assert!(!file.sql().contains('\r'), "{} has CRLF", file.name());
        }
    }

    async fn schema(db: &mut Db) -> Vec<Value> {
        toasty::sql::query("SELECT type, name, tbl_name, sql FROM sqlite_schema WHERE tbl_name != '__toasty_migrations' ORDER BY type, name")
            .exec(db).await.unwrap()
    }

    #[tokio::test]
    async fn migrated_schema_matches_the_models() {
        let mut pushed = connect("sqlite::memory:").await.unwrap();
        pushed.push_schema().await.unwrap();
        let mut migrated = open_url("sqlite::memory:").await.unwrap();
        assert_eq!(schema(&mut pushed).await, schema(&mut migrated).await);
    }

    #[tokio::test]
    async fn migrates_a_fresh_database() {
        let path = std::env::temp_dir().join(format!("pippo-test-{}.db", repo::new_id()));
        let db = open(&path).await.unwrap();
        assert!(repo::list_providers(&db).await.unwrap().is_empty());
        assert_eq!(repo::default_model(&db).await.unwrap(), None);
        let conversation = repo::create_conversation(&db).await.unwrap();
        drop(db);
        let db = open(&path).await.unwrap();
        assert_eq!(repo::list_conversations(&db).await.unwrap(), [conversation]);
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
