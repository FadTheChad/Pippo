//! Aggregate-specific queries over a shared database handle.
mod conversations;
mod library;
mod notes;
mod providers;
#[cfg(test)]
mod tests;

pub use conversations::*;
pub use library::*;
pub use notes::*;
pub use providers::*;

use super::models::AppSetting;
use crate::error::{AppError, AppResult};
use std::ops::AsyncFnOnce;
use std::time::{SystemTime, UNIX_EPOCH};
use toasty::{schema::Load, stmt::IntoStatement, Db};

/// Native Toasty insert builder for a model.
pub type Create<M> = <M as toasty::schema::Model>::Create;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

// Toasty needs a mutable executor; cloning the pooled handle shares its connections.
async fn run<Q>(db: &Db, query: Q) -> AppResult<<Q::Returning as Load>::Output>
where
    Q: IntoStatement,
    Q::Returning: Load,
{
    Ok(query.into_statement().exec(&mut db.clone()).await?)
}

async fn transaction<T>(
    db: &Db,
    action: impl AsyncFnOnce(&mut toasty::Transaction<'_>) -> AppResult<T>,
) -> AppResult<T> {
    let mut handle = db.clone();
    let mut tx = handle.transaction().await?;
    let value = action(&mut tx).await?;
    tx.commit().await?;
    Ok(value)
}

async fn required<Q, T>(db: &Db, query: Q, entity: &str) -> AppResult<T>
where
    Q: IntoStatement,
    Q::Returning: Load<Output = Option<T>>,
{
    run(db, query)
        .await?
        .ok_or_else(|| AppError::NotFound(entity.into()))
}

async fn setting(exec: &mut dyn toasty::Executor, key: &str) -> AppResult<Option<String>> {
    Ok(AppSetting::filter_by_key(key)
        .first()
        .exec(exec)
        .await?
        .map(|s| s.value))
}

// Replace a setting inside the caller's transaction.
async fn put_setting(exec: &mut dyn toasty::Executor, key: &str, value: &str) -> AppResult<()> {
    AppSetting::filter_by_key(key).delete().exec(exec).await?;
    AppSetting::create()
        .key(key)
        .value(value)
        .exec(exec)
        .await?;
    Ok(())
}

/// `%needle%` with `LIKE` wildcards in `needle` matched literally.
fn like_contains(needle: &str) -> String {
    let mut pattern = String::with_capacity(needle.len() + 2);
    pattern.push('%');
    for c in needle.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}
