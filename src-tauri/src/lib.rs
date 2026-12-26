#[cfg(all(feature = "pdf-export", any(debug_assertions, test)))]
use specta_typescript::Typescript;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_specta::{collect_commands, Builder};

pub mod ai;
pub mod books;
pub mod commands;
pub mod db;
pub mod error;
#[cfg(feature = "pdf-export")]
pub mod pdf;
pub mod runs;
pub mod secrets;
mod text;

pub(crate) fn app_data_dir(app: &tauri::AppHandle) -> error::AppResult<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| error::AppError::Io(e.to_string()))
}

fn specta_builder() -> Builder<tauri::Wry> {
    macro_rules! with_exports {
        ($($extra:ident),*) => { Builder::<tauri::Wry>::new().commands(collect_commands![
        commands::chat::send_message,
        commands::chat::cancel_message,
        ai::thinking::thinking_options,
        commands::projects::attach_project,
        commands::projects::restore_project,
        commands::projects::promote_project,
        commands::projects::forget_saved_project,
        commands::projects::disconnect_project,
        commands::projects::project_access,
        commands::projects::resolve_project_change,
        commands::books::list_books,
        commands::books::book_note_count,
        commands::books::import_book,
        commands::books::get_book,
        commands::books::rename_book,
        commands::books::delete_book,
        commands::books::touch_book,
        commands::notes::list_notes,
        commands::notes::create_note,
        commands::notes::search_notes,
        commands::notes::get_note,
        commands::notes::recover_note,
        commands::notes::save_note,
        commands::notes::delete_note,
        commands::notes::export_note_to_file,
        $(commands::notes::$extra,)*
        commands::notes::generate_note,
        commands::notes::cancel_note,
        commands::conversations::list_conversations,
        commands::conversations::create_conversation,
        commands::conversations::rename_conversation,
        commands::conversations::set_conversation_pinned,
        commands::conversations::delete_conversation,
        commands::conversations::get_messages,
        commands::conversations::search_conversations,
        commands::conversations::reply_versions,
        commands::conversations::restore_reply,
        commands::conversations::export_conversation_to_file,
        commands::providers::list_providers,
        commands::providers::save_provider,
        commands::providers::delete_provider,
        commands::providers::list_models,
        commands::providers::get_default_model,
        commands::providers::set_conversation_model,
        commands::providers::set_default_model,
    ]) };
    }
    #[cfg(feature = "pdf-export")]
    let builder = with_exports!(preview_note_pdf, export_note_pdf, note_pdf_themes);
    #[cfg(not(feature = "pdf-export"))]
    let builder = with_exports!();
    builder
}

/// macOS keeps the native traffic lights over our content; Windows and Linux
/// (GNOME, KDE, X11, Wayland) draw their own controls in the web UI.
fn create_main_window(app: &tauri::App) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Pippo")
        .inner_size(1200.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .center();

    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);

    builder.build()?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = specta_builder();

    // Only the full command set may generate the shared TypeScript bindings.
    #[cfg(all(debug_assertions, feature = "pdf-export"))]
    builder
        .export(Typescript::default(), "../src/bindings.ts")
        .expect("Failed to export typescript bindings");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(builder.invoke_handler())
        .manage(runs::CancelRegistry::default())
        .manage(ai::projects::Projects::default())
        .manage(commands::providers::ModelCache::default())
        .setup(|app| {
            let secrets = secrets::Secrets::keychain(&app.config().identifier)?;
            let db = tauri::async_runtime::block_on(async {
                let db = db::init(app.handle()).await?;
                if let Err(e) =
                    commands::books::recover_book_files(app_data_dir(app.handle())?, &db).await
                {
                    eprintln!("Could not recover staged book files: {e}");
                }
                // Cleanup only; a failure must not block startup.
                if let Err(e) = db::repo::fail_interrupted_notes(&db).await {
                    eprintln!("could not mark interrupted notes as failed: {e}");
                }
                Ok::<_, error::AppError>(db)
            })?;
            app.manage(db);
            app.manage(secrets);
            create_main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(all(test, feature = "pdf-export"))]
mod tests {
    /// `cargo test --lib export_bindings` regenerates `src/bindings.ts` without launching the app.
    #[test]
    #[ignore = "explicit generation only"]
    fn export_bindings() {
        super::specta_builder()
            .export(super::Typescript::default(), "../src/bindings.ts")
            .expect("Failed to export typescript bindings");
    }
}
