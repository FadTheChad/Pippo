use crate::error::{AppError, AppResult};
use tauri_plugin_dialog::DialogExt;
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
    #[test]
    fn export_names() {
        assert_eq!(file_stem("Étude / one"), "Étude-one");
        assert_eq!(file_stem("  "), "Pippo");
        assert_eq!(file_stem("con"), "Pippo-con");
    }
}
