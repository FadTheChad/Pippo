# Pippo

Pippo is a local-first desktop AI chat app with a PDF library and notes. Chats, books and notes are stored on your machine. Provider calls are made from the Rust backend, not the webview.

- **Chat** with streaming responses, reasoning and tool calls. A new chat opens as soon as the app starts.
- **Library** of PDFs, split into chapters locally. Generate notes per section, and let chats read the books you have added.
- **Themes** in light and dark: Paper, Ocean, Forest, Retro and Carbon.

## Stack

- Desktop shell and backend: Tauri 2, Rust, SQLite (Toasty), Specta-generated IPC bindings
- Frontend: Vue 3, Vite, Nuxt UI 4, Tailwind CSS 4, AI SDK (`@ai-sdk/vue`)
- Tooling: Bun, Biome, Vitest

## Development

Install dependencies:

```sh
bun install --frozen-lockfile
```

Run the desktop app in development:

```sh
bun tauri dev
```

Check and build the frontend:

```sh
bunx --no-install vue-tsc --noEmit
bunx --no-install vite build
```

Lint and test:

```sh
bunx --no-install biome check
bunx --no-install vitest --watch=false
```

Rust, from `src-tauri`:

```sh
cargo test --lib
```

After changing Tauri command signatures or exported types, regenerate bindings with `cargo test --lib export_bindings` from `src-tauri`.

Package the desktop app with `bun tauri build`.

## Documentation

- [docs/DESIGN.md](docs/DESIGN.md): design system, themes, motion and copy rules
- [AGENTS.md](AGENTS.md): architecture notes and contributor workflow

## License

GPL-3.0. See [LICENSE](LICENSE).
