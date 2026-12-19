use std::path::Path;

use crate::error::{AppError, AppResult};
use tauri_plugin_dialog::DialogExt;
use tempfile::NamedTempFile;
use tokio::{fs::File, io::AsyncWriteExt, task::spawn_blocking};

/// Shared native save dialog; cancellation is distinct from a failed write.
pub(super) async fn destination(
    app: &tauri::AppHandle,
    title: &str,
    extension: &str,
) -> AppResult<Option<std::path::PathBuf>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(format!("{}.{extension}", file_stem(title)))
        .add_filter(
            if extension == "md" { "Markdown" } else { "PDF" },
            &[extension],
        )
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    rx.await
        .map_err(|e| AppError::Io(e.to_string()))?
        .map(|p| p.into_path().map_err(|e| AppError::Io(e.to_string())))
        .transpose()
}

/// Keep the previous export untouched until all bytes are safely on disk.
pub(super) async fn write(path: &Path, bytes: &[u8]) -> AppResult<()> {
    write_with(path, async |file| file.write_all(bytes).await).await
}

async fn write_with(
    path: &Path,
    render: impl AsyncFnOnce(&mut File) -> std::io::Result<()>,
) -> AppResult<()> {
    let path = path.to_owned();
    let (path, temp) = spawn_blocking(move || {
        let temp = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        std::io::Result::Ok((path, temp))
    })
    .await
    .map_err(|e| AppError::Io(e.to_string()))??;
    // Retain the cleanup guard and write through the original handle. Reopening
    // the temporary path would introduce a race in shared directories.
    let (file, temp_path) = temp.into_parts();
    let mut file = File::from_std(file);
    render(&mut file).await?;
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    spawn_blocking(move || temp_path.persist(path))
        .await
        .map_err(|e| AppError::Io(e.to_string()))?
        .map_err(|e| e.error.into())
}

fn file_stem(title: &str) -> String {
    let name = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let name: String = name.chars().take(80).collect();
    let trimmed = name.trim_end_matches('-');
    let upper = trimmed.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper
                .strip_prefix(prefix)
                .is_some_and(|suffix| suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit())
        });
    if trimmed.is_empty() {
        "Pippo".into()
    } else if reserved {
        format!("Pippo-{trimmed}")
    } else {
        trimmed.into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_incomplete_export_never_replaces_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.pdf");
        write(&path, b"original").await.unwrap();
        let result = write_with(&path, async |file| {
            file.write_all(b"partial").await?;
            file.flush().await?;
            Err(std::io::Error::other("disk full"))
        })
        .await;
        assert!(matches!(result, Err(AppError::Io(message)) if message == "disk full"));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        write(&path, b"new").await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn export_names() {
        assert_eq!(file_stem("Étude / one"), "Étude-one");
        assert_eq!(file_stem("  "), "Pippo");
        assert_eq!(file_stem("con"), "Pippo-con");
    }
}
