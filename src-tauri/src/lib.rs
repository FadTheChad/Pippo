use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Typescript;
use tauri_specta::{collect_commands, collect_events, Builder, Event};
use toasty::Db;

pub mod ai;
pub mod commands;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
#[specta::specta] // <- lets specta see this command's types
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[derive(Serialize, Type)]
pub struct Person {
    pub name: String,
    pub age: i16,
}

#[tauri::command]
#[specta::specta]
fn get_person() -> Person {
    Person {
        name: "Alice".to_string(),
        age: 30,
    }
}

// A type-safe event. Emit it from Rust, listen for it on the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct DemoEvent(pub String);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = Builder::new()
        .commands(collect_commands![
            greet,
            get_person,
            commands::chat::send_message
        ])
        .events(collect_events![DemoEvent]);

    #[cfg(debug_assertions)] // only export bindings.ts in dev builds
    builder
        .export(Typescript::default(), "../src/bindings.ts")
        .expect("Failed to export typescript bindings");

    let db = tauri::async_runtime::block_on(async {
        let db = Db::builder()
            .models(toasty::models!(crate::*))
            .connect("sqlite://data.db")
            .await
            .expect("failed to connect to SQLite");

        db.push_schema()
            .await
            .expect("failed to initialize SQLite schema");

        db
    });

    tauri::Builder::default()
        .manage(db)
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
