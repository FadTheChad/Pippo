//! SQLite persistence (toasty).

pub mod models;
pub mod repo;

use std::path::Path;
use tauri::{AppHandle, Manager};
use toasty::migration::{MigrationFile, MigrationSet};
use toasty::Db;

use crate::error::{AppError, AppResult};
use crate::secrets::Secrets;

const DB_FILE: &str = "pippo-v2.db";

/// Applied in order; each id runs once and is recorded in `__toasty_migrations`.
/// Never edit a shipped migration: add a new one.
const MIGRATION_FILES: &[MigrationFile] = &[
    MigrationFile::new(
        1,
        "baseline",
        include_str!("../../migrations/0001_baseline.sql"),
    ),
    MigrationFile::new(
        2,
        "providers",
        include_str!("../../migrations/0002_providers.sql"),
    ),
    MigrationFile::new(
        3,
        "library",
        include_str!("../../migrations/0003_library.sql"),
    ),
];

/// Opens (creating on first run) and migrates the database inside the app data dir.
pub async fn init(app: &AppHandle) -> AppResult<Db> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Database(e.to_string()))?;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| AppError::Database(e.to_string()))?;
    open(&dir.join(DB_FILE)).await
}

async fn open(path: &Path) -> AppResult<Db> {
    open_url(&format!("sqlite://{}", path.display())).await
}

pub(crate) async fn open_url(url: &str) -> AppResult<Db> {
    let db = Db::builder()
        .models(toasty::models!(
            models::Provider,
            models::AppSetting,
            models::Conversation,
            models::StoredMessage,
            models::Book,
            models::BookSection,
            models::Note
        ))
        .connect(url)
        .await?;
    MigrationSet::new(MIGRATION_FILES).apply(&db).await?;
    Ok(db)
}

/// Moves API keys carried over from the pre-keychain schema into the keychain.
/// A key leaves the database only once the keychain holds it.
pub async fn move_legacy_keys(db: &Db, secrets: &Secrets) -> AppResult<()> {
    for mut provider in repo::all_providers(db).await? {
        let Some(key) = provider.legacy_api_key.clone() else {
            continue;
        };
        secrets.set(&provider.id, &key)?;
        let mut conn = db.clone();
        provider
            .update()
            .legacy_api_key(None)
            .exec(&mut conn)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use toasty::stmt::Value;

    use super::*;

    /// The models as they were before migrations existed.
    mod legacy {
        #[derive(Debug, Clone, PartialEq, toasty::Model)]
        pub struct AiConfig {
            #[key]
            #[auto]
            pub id: u64,
            pub model: String,
            pub api_key: String,
            pub base_url: Option<String>,
        }

        #[derive(Debug, Clone, PartialEq, toasty::Model)]
        pub struct Conversation {
            #[key]
            pub id: String,
            pub title: String,
            pub pinned: bool,
            pub created_at: i64,
            pub updated_at: i64,
        }

        #[derive(Debug, Clone, PartialEq, toasty::Model)]
        pub struct StoredMessage {
            #[key]
            pub id: String,
            #[index]
            pub conversation_id: String,
            pub role: String,
            pub content: String,
            pub reasoning: Option<String>,
            pub tool_calls: Option<String>,
            pub created_at: i64,
        }
    }

    /// A database file in the temp dir, removed on drop.
    struct TempDb(std::path::PathBuf);

    impl TempDb {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("pippo-test-{}.db", repo::new_id())))
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    async fn legacy_db(url: &str) -> Db {
        let db = Db::builder()
            .models(toasty::models!(
                legacy::AiConfig,
                legacy::Conversation,
                legacy::StoredMessage
            ))
            .connect(url)
            .await
            .unwrap();
        db.push_schema().await.unwrap();
        db
    }

    async fn query(db: &Db, sql: &str) -> Vec<Value> {
        let mut conn = db.clone();
        toasty::sql::query(sql).exec(&mut conn).await.unwrap()
    }

    async fn exec(db: &Db, sql: &str) {
        let mut conn = db.clone();
        toasty::sql::statement(sql).exec(&mut conn).await.unwrap();
    }

    const MASTER: &str = "SELECT type, name, tbl_name, sql FROM sqlite_master \
                          WHERE name != '__toasty_migrations' ORDER BY name";

    /// Columns and indexes, which `ALTER TABLE` changes without matching
    /// `CREATE TABLE` text byte for byte.
    async fn shape(db: &Db) -> Vec<Value> {
        let mut shape = query(
            db,
            "SELECT m.name, p.name, p.type, p.\"notnull\", p.pk \
             FROM sqlite_master m JOIN pragma_table_info(m.name) p \
             WHERE m.type = 'table' AND m.name NOT IN ('__toasty_migrations', 'sqlite_sequence') \
             ORDER BY m.name, p.cid",
        )
        .await;
        shape.extend(
            query(
                db,
                "SELECT name, tbl_name FROM sqlite_master WHERE type = 'index' ORDER BY name",
            )
            .await,
        );
        shape
    }

    #[test]
    fn migrations_split_on_lf_breakpoints() {
        for file in MIGRATION_FILES {
            assert!(!file.sql().contains('\r'), "{} has CRLF", file.name());
        }
    }

    #[tokio::test]
    async fn baseline_matches_the_schema_push_schema_created() {
        let pushed = legacy_db("sqlite::memory:").await;
        let migrated = Db::builder()
            .models(toasty::models!(legacy::AiConfig))
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MigrationSet::new(&MIGRATION_FILES[..1])
            .apply(&migrated)
            .await
            .unwrap();
        assert_eq!(query(&pushed, MASTER).await, query(&migrated, MASTER).await);
    }

    #[tokio::test]
    async fn migrated_schema_matches_the_models() {
        let pushed = Db::builder()
            .models(toasty::models!(
                models::Provider,
                models::AppSetting,
                models::Conversation,
                models::StoredMessage,
                models::Book,
                models::BookSection,
                models::Note
            ))
            .connect("sqlite::memory:")
            .await
            .unwrap();
        pushed.push_schema().await.unwrap();
        let migrated = open_url("sqlite::memory:").await.unwrap();
        assert_eq!(shape(&pushed).await, shape(&migrated).await);
    }

    #[tokio::test]
    async fn migrates_legacy_data_and_moves_keys_to_the_keychain() {
        let file = TempDb::new();
        let legacy = legacy_db(&format!("sqlite://{}", file.0.display())).await;
        exec(
            &legacy,
            "INSERT INTO ai_configs (id, model, api_key, base_url) VALUES \
             (1, 'openrouter/anthropic/claude-sonnet-4.5', 'sk-or', NULL), \
             (2, 'openai/local-model', '', ' http://localhost:1234/v1 '), \
             (3, 'openai/gpt-5.5', 'sk-oa', ''), \
             (4, 'gcp.gemini/gemini-2.5-pro', 'g', NULL), \
             (5, 'xai/grok-4', 'x', 'https://api.x.ai/v1')",
        )
        .await;
        exec(
            &legacy,
            "INSERT INTO conversations VALUES ('c1', 'Trip', 1, 10, 20)",
        )
        .await;
        exec(
            &legacy,
            "INSERT INTO stored_messages VALUES \
             ('m1', 'c1', 'user', 'hi', NULL, NULL, 11), \
             ('m2', 'c1', 'assistant', 'hello', 'think', NULL, 12)",
        )
        .await;
        drop(legacy);

        let db = open(&file.0).await.unwrap();
        let rows = query(
            &db,
            "SELECT id, kind, name, base_url, legacy_api_key FROM providers ORDER BY created_at",
        )
        .await;
        let text = |v: Option<&str>| v.map_or(Value::Null, |v| Value::String(v.into()));
        let row = |id, kind, name, url, key| {
            Value::record_from_vec(vec![
                text(Some(id)),
                text(Some(kind)),
                text(Some(name)),
                text(url),
                text(key),
            ])
        };
        let compatible = "OpenAI-compatible";
        assert_eq!(
            rows,
            [
                row("legacy-1", "openrouter", "OpenRouter", None, Some("sk-or")),
                row(
                    "legacy-2",
                    "openaiCompatible",
                    compatible,
                    Some("http://localhost:1234/v1"),
                    None
                ),
                row("legacy-3", "openai", "OpenAI", None, Some("sk-oa")),
                row("legacy-4", "gemini", "Gemini", None, Some("g")),
                row(
                    "legacy-5",
                    "openaiCompatible",
                    compatible,
                    Some("https://api.x.ai/v1"),
                    Some("x")
                ),
            ]
        );
        assert_eq!(
            repo::default_model(&db).await.unwrap(),
            Some(("legacy-1".into(), "anthropic/claude-sonnet-4.5".into()))
        );

        let secrets = Secrets::memory();
        move_legacy_keys(&db, &secrets).await.unwrap();
        assert_eq!(secrets.get("legacy-1").unwrap().as_deref(), Some("sk-or"));
        assert_eq!(secrets.get("legacy-2").unwrap(), None);
        assert!(query(
            &db,
            "SELECT id FROM providers WHERE legacy_api_key IS NOT NULL"
        )
        .await
        .is_empty());

        let conv = repo::get_conversation(&db, "c1").await.unwrap();
        assert_eq!((conv.title.as_str(), conv.pinned), ("Trip", true));
        assert_eq!(conv.model, None);
        let messages = repo::messages(&db, "c1").await.unwrap();
        assert_eq!(
            messages
                .iter()
                .map(|m| (m.id.as_str(), m.content.as_str()))
                .collect::<Vec<_>>(),
            [("m1", "hi"), ("m2", "hello")]
        );
        assert_eq!(messages[1].reasoning.as_deref(), Some("think"));
        assert!(query(
            &db,
            "SELECT name FROM sqlite_master WHERE name = 'ai_configs'"
        )
        .await
        .is_empty());

        let report = MigrationSet::new(MIGRATION_FILES).apply(&db).await.unwrap();
        assert_eq!((report.applied(), report.skipped()), (0, 3));
    }

    #[tokio::test]
    async fn migrates_a_fresh_database() {
        let file = TempDb::new();
        let db = open(&file.0).await.unwrap();
        assert!(repo::all_providers(&db).await.unwrap().is_empty());
        assert_eq!(repo::default_model(&db).await.unwrap(), None);
        repo::create_conversation(&db).await.unwrap();
        drop(db);

        let db = open(&file.0).await.unwrap();
        assert_eq!(repo::all_conversations(&db).await.unwrap().len(), 1);
    }
}
