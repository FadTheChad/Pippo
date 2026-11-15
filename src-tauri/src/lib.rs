use specta_typescript::Typescript;
use tauri::Manager;
use tauri_specta::{collect_commands, Builder};

pub mod ai;
pub mod commands;
pub mod db;
pub mod error;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = Builder::<tauri::Wry>::new().commands(collect_commands![
        commands::chat::send_message,
        commands::chat::cancel_message,
        commands::conversations::list_conversations,
        commands::conversations::create_conversation,
        commands::conversations::rename_conversation,
        commands::conversations::set_conversation_pinned,
        commands::conversations::delete_conversation,
        commands::conversations::get_messages,
        commands::conversations::delete_messages_from,
        commands::conversations::search_conversations,
        commands::conversations::export_conversation,
        commands::settings::get_ai_settings,
        commands::settings::save_ai_settings,
    ]);

    #[cfg(debug_assertions)] // only export bindings.ts in dev builds
    builder
        .export(Typescript::default(), "../src/bindings.ts")
        .expect("Failed to export typescript bindings");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(builder.invoke_handler())
        .manage(ai::AiService)
        .manage(ai::cancel::CancelRegistry::default())
        .setup(|app| {
            let db = tauri::async_runtime::block_on(db::init(app.handle()))?;
            app.manage(db);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
