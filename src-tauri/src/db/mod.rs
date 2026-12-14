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
            models::Note,
            models::NotePart,
            models::ReplyVariant
        ))
        .connect(url)
        .await?)
}

pub(crate) async fn open_url(url: &str) -> AppResult<Db> {
    let db = connect(url).await?;
    MIGRATIONS.apply(&db).await?;
    // Existing messages predate sequence numbers. Preserve insertion order for timestamp ties.
    toasty::sql::statement("WITH ordered AS MATERIALIZED (SELECT id, row_number() OVER (PARTITION BY conversation_id ORDER BY created_at, rowid) AS seq FROM messages WHERE sequence IS NULL) UPDATE messages SET sequence = ordered.seq FROM ordered WHERE messages.id = ordered.id")
        .exec(&mut db.clone()).await?;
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

    async fn schema(db: &mut Db) -> (Vec<Value>, Vec<Value>) {
        // SQLite rewrites CREATE TABLE formatting on ALTER. Compare the actual
        // columns and indexes rather than the stored spelling of the DDL.
        let columns = toasty::sql::query(
            r#"SELECT t.name, c.name, c.type, c."notnull", c.dflt_value, c.pk
               FROM sqlite_schema AS t CROSS JOIN pragma_table_info(t.name) AS c
               WHERE t.type = 'table' AND t.name NOT IN ('__toasty_migrations', 'sqlite_sequence')
               ORDER BY t.name, c.cid"#,
        )
        .exec(db)
        .await
        .unwrap();
        let indexes = toasty::sql::query(
            r#"SELECT t.name, i.name, i."unique", c.name
               FROM sqlite_schema AS t CROSS JOIN pragma_index_list(t.name) AS i
               CROSS JOIN pragma_index_info(i.name) AS c
               WHERE t.type = 'table' AND t.name NOT IN ('__toasty_migrations', 'sqlite_sequence')
               ORDER BY t.name, i.name, c.seqno"#,
        )
        .exec(db)
        .await
        .unwrap();
        (columns, indexes)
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
