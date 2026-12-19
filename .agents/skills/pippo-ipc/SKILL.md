---
name: pippo-ipc
description: Change a Tauri command, DTO, channel payload or serialized error.
---

Trace the caller through src/bindings.ts to the Rust command and its aggregate. Check both serialization directions, nulls and error kinds. Register commands in specta_builder. From src-tauri regenerate with `cargo test --lib export_bindings -- --ignored` using default features. Never hand-edit bindings. At root build Vite before vue-tsc and exercise the affected callers.
