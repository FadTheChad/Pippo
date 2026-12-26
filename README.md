# Pippo

Pippo is a local-first desktop AI chat app with a PDF library and notes. Chats, books and notes are stored on your machine. Provider calls are made from the Rust backend, not the webview.

- **Chat** with streaming responses, reasoning, tool calls and LaTeX math. A new chat opens as soon as the app starts. Type `/` for commands such as `/connect`, `/model`, `/rename` and `/export`.
- **Library** of PDFs, split into chapters locally. Ask about a section or a saved note, open cited passages in the reader, and continue interrupted notes from their last completed part. The reader remembers page, offset and zoom.
- **Source access** is off by default. Each chat can use selected books or the whole library. Reading and importing PDFs are local; asking about a source and generating notes send the relevant text to your chosen model.
- **Providers**: OpenAI, Anthropic, Gemini, OpenRouter, DeepSeek, Ollama and OpenAI-compatible servers. API keys stay in the OS keychain.
- **Themes** in light and dark: Paper, Ocean, Forest, Retro and Carbon.

`Ctrl/Cmd+K` searches chats, books, notes and actions. **Search chats** in the sidebar filters conversations by title or visible message text. Choose an excerpt to jump to that message. Escape clears the filter. On the chapter tree, Enter opens a section and Space selects it for notes. On the tab strip, Alt+Left/Right reorders a focused tab. The interface respects the system reduced-motion setting.

## Working with a project

Choose **Context → Choose folder** in a chat. If library access is already on, open the source selection in the composer. Pick a dedicated working directory, not your home folder. Pippo can list folders, read UTF-8 text files and search for literal text within a file. Try “List the chapters and find where the narrator first appears in chapter 2.” This is separate from book library access. The selected provider receives requested file content.

New folders are read-only. Open the folder in the composer to change access. **Review changes** lets you **Apply** or **Decline** each proposed file change. **Apply automatically** writes immediately without asking and keeps the diff in chat. Pippo remembers the access mode per chat. If the file changed on disk, the write is refused. Stop or disconnect to cancel pending work; this does not undo completed writes. Folder access does not include shell commands or deletion.

Ask Pippo to find files by glob (`src/**/*.vue`), search across files with literal text or a regular expression, and read specific lines. Patterns are relative to the project root. Search results include paths, line numbers and surrounding text. If a scan hits its limit, narrow the folder or pattern. Pippo respects nested `.gitignore` rules and skips hidden files, dependency folders and build output.

An applied edit stays in chat history even if the reply is stopped or fails. There is no default model-call cap. Set `PIPPO_MAX_MODEL_CALLS` to a positive integer to bound provider requests per reply, including the final answer. One request can contain several tool calls. Stop, context budgets and repeated or failing tool-round guards still apply.

Ask for several changes together, for example “Update the title, heading and footer in `index.html`, then update the stylesheet.” Pippo can group replacements in one file into a single diff. Each match must be unique in the original file and must not overlap another replacement. In review mode, approve each file separately; declining a later file does not undo earlier approvals.

Replies can continue past ten tool rounds. Pippo stops after three identical rounds with unchanged results or four consecutive rounds where every call failed. Longer runs can consume more provider tokens. **Stop** is available throughout; model context and file limits still apply.

Saved chats remember the folder and access mode across restarts. Disconnect to forget the folder. If it is unavailable, choose it again or forget it. Expand a file action to inspect the saved read, listing, search results, written code or numbered edit with nearby lines. These are local snapshots, not the current contents on disk. Older actions can only show what was recorded at the time.

Open **Thinking** beside Send to set the next reply’s reasoning effort. Pippo uses the model’s own levels when available. If none are listed, any provider can try **Off**, **Minimal**, **Low**, **Medium**, **High**, **Extra high** (`xhigh`) or **Max**. These unverified levels may be ignored or rejected. Off requests no reasoning; **Auto** sends no override. Each saved chat remembers your choice per provider profile and model, as well as unfinished prompt text.

The status bar shows activity and message count. Open background activity to jump to another reply, a pending review, notes or imports. When the provider reports usage, it also shows input and output tokens for the latest model request in this session. The context meter compares input tokens with the model’s known input limit. It does not estimate unsent drafts or add multiple tool calls together.

## Reading and writing

Open a book and choose **New note** in the navigation rail to write without a model. **Edit** opens the formatting toolbar when the document can be represented faithfully; switch to **Markdown** for direct control. Long notes and notes with math, tables or code can open in Markdown automatically. Save to commit your edits. Editing and saving an interrupted note ends its resumable generation.

Open **Split view** on a wide workspace to read alongside a note. Drag the separator or focus it and use the arrow keys. On narrow windows use **Book navigation** to switch chapters and notes. **Follow current section** resets manual selection. Use right-click or the available actions menus for shortcuts.

Selecting a chapter for notes includes its subsections. Check the selection summary before generating. Continuing an interrupted note regenerates its unfinished part. If Pippo cannot confirm a save, keep the window open and retry or copy the text before leaving.

For portable copies use Markdown export. Standard builds also support direct PDF saving. Jump to a page or zoom in to inspect the preview without changing the exported document. A table of contents requires at least two headings. See [local data and model access](docs/DATA.md) before moving or backing up your library.

## Stack

- Desktop shell and backend: Tauri 2, Rust, SQLite (Toasty), Specta-generated IPC bindings
- Frontend: Vue 3, Vite, Nuxt UI 4, Tailwind CSS 4, AI SDK (`@ai-sdk/vue`)
- Tooling: Bun, Biome, Vitest

## Development

The desktop UI targets WebKit/Safari 16.4+ and Chromium/WebView2 111+ (Tailwind 4). PDF export uses bundled book typefaces and Noto CJK, plus installed offline script fallbacks. When a character cannot be typeset the preview reports it before saving. Regenerated replies can be switched back using **Reply versions** on the latest answer.

Install [Tauri's platform prerequisites](https://v2.tauri.app/start/prerequisites/), Rust stable, Bun and Node.js. Linux needs WebKitGTK 4.1, GTK 3, D-Bus and an unlocked Secret Service keychain. Windows needs MSVC build tools and WebView2; macOS needs Xcode command line tools. See `.github/workflows/check.yml` for the Ubuntu package list and tool versions.

Install dependencies:

```sh
bun install --frozen-lockfile
```

Run the desktop app in development:

```sh
bun tauri dev
```

For development without Typst, use `bun tauri dev -- --no-default-features`. The `--` forwards the flag to Cargo. PDF reading still works; notes export as Markdown only.

Check and build the frontend:

```sh
bunx --no-install vite build
bunx --no-install vue-tsc --noEmit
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

After changing Tauri command signatures or exported types, regenerate bindings with `cargo test --lib export_bindings -- --ignored` from `src-tauri`. Ordinary tests do not write generated files. A clean frontend build runs Vite first to generate UI declarations.

Database migrations are generated by the Toasty CLI (`cargo install toasty-cli --no-default-features --features sqlite`). After changing `src-tauri/src/db/models.rs`, run `toasty migrate generate --name <name>` from `src-tauri` and commit the files it writes under `src-tauri/toasty/`.

Package the desktop app with `bun tauri build`.

For a smaller **Markdown-only export** build, use `bun tauri build -- --no-default-features`. This omits Typst, its export fonts and PDF generation, not PDF import, reading, notes or chat. Check the lean backend with `cargo check --locked --lib --no-default-features` from `src-tauri`. Always regenerate bindings with the default features.

## Documentation

- [docs/DESIGN.md](docs/DESIGN.md): design system, themes, motion and copy rules
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): application boundaries and document decisions
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md): isolate scrolling, editing, streaming and export performance
- [.agents/skills](.agents/skills): focused contributor workflows
- [AGENTS.md](AGENTS.md): architecture notes and contributor workflow

## License

GPL-3.0. See [LICENSE](LICENSE).
