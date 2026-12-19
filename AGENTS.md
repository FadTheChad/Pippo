# Pippo agent instructions

## Tooling and verification

- Focused workflows live under `.agents/skills/` (UI, IPC, streaming, database, reader performance, document export). See `docs/ARCHITECTURE.md` for lifecycle boundaries and `docs/PERFORMANCE.md` for platform comparisons.
- Rust's default `pdf-export` feature controls direct PDF output. Generate bindings **only** with default features; also check `cargo check --locked --lib --no-default-features` when changing IPC or exports. Lean builds still read PDFs and export Markdown.
- Keep saved Markdown canonical. A visual editor must round-trip unmodified text before accepting edits. Do not send generated deltas through an editable document.

- Use Bun for JavaScript dependencies and tooling; keep `bun.lock` as the lockfile. Install with `bun install --frozen-lockfile` unless changing dependencies.
- Prefer builds and finite checks. Do not launch dev servers, previews, the desktop app, or `cargo run` unless explicitly requested; avoid `run` command invocations.
- Frontend build from the repository root: `bunx --no-install vite build`, then `bunx --no-install vue-tsc --noEmit`. Vite generates the declarations needed by a clean checkout. These reproduce the `build` script in order; `bun build` invokes Bun's bundler instead of that script.
- Lint: `bunx --no-install biome check`. Do not manually reformat code; use `bunx --no-install biome check --write <changed-files>` for supported files and `cargo fmt` from `src-tauri` for Rust. Biome handles Vue and Tailwind CSS here.
- Tests use Vitest (Node by default; mounted Vue interaction tests opt into happy-dom), not Bun's test runner: `bunx --no-install vitest --watch=false`; focus with `bunx --no-install vitest --watch=false src/transport.test.ts` (optionally `-t "test name"`). Discovery is limited to `src/**/*.test.ts`.
- Rust commands run from `src-tauri`: `cargo build` and `cargo test --lib`. Frontend builds do not validate Rust. For desktop packaging use `bun tauri build`; its configured hook invokes `bun run build` internally.

## Visual review for UI changes

- Follow `pippo-ui` and the release checks in `docs/DESIGN.md`. Inspect the rendered app, not just component tests or DOM measurements.
- For a finite browser check, use Bun JS eval to serve the production `dist/` on `127.0.0.1` with an ephemeral port (`Bun.serve`), then open an isolated Chromium tab with `browser.open`. Use sample Tauri IPC responses via `init_scripts` when native data is needed. Keep fixtures out of the app and never use personal data or real provider accounts.
- Exercise the changed controls with pointer and keyboard. Capture **720×480 and 1280×800, each in light and dark mode**. Include empty states, long content and relevant transitions such as reopening a pending review or restoring a saved diff. Check focus, Escape and reduced motion.
- Wait for the expected UI, fonts and finite transitions to settle. Use `await tab.screenshot()` and **look at each image**. If images are omitted, capture one at a time or open the saved image with `read`. Check for clipping, missing icons, cramped labels, unintended scrolling and actions hidden behind fixed UI. Use `getBoundingClientRect()` to diagnose overlaps, especially against the composer.
- After a fix, rebuild and repeat the affected interaction and screenshots. Close the tabs and stop the temporary server in `finally`. Report the runtime, fixture use and any unverified native behavior; browser screenshots do not verify Tauri dialogs or filesystem operations.
## Documentation and component selection

- Keep Pippo's UI understated and distinctive. Avoid generic AI-generated design patterns: repeated headings, explanatory subtitles for obvious controls, promotional filler, and cards nested inside cards. Each label should help someone make a decision.
- Give visual choices useful previews and concise descriptions. Build character through composition, typography, and considered colors rather than extra copy, decorative icons, or stock dashboard layouts.
- Design themes as complete palettes in both light and dark mode. Keep large chat backgrounds low in saturation, surface contrast gentle, and accents restrained; check the chat canvas, sidebar, prompt, and overlays together rather than swapping stock color scales.
- Theme colors belong only in the central CSS palette definitions. Components, previews, syntax highlighting, and startup code must consume semantic tokens; never write literal background colors to the document or duplicate palette values in TypeScript. Startup may restore theme/mode selectors, but CSS owns the colors. Verify the root, message canvas, prompt fade, and code blocks across every palette and mode when changing theme behavior.

- For UI work, always consult [Nuxt UI's llms.txt](https://ui.nuxt.com/llms.txt) and the relevant component docs, plus [Vue docs](https://vuejs.org/guide/) for Vue behavior. Use the [Nuxt UI Vue installation guide](https://ui.nuxt.com/docs/getting-started/installation/vue); this app uses Vue 3 + Vite + Nuxt UI 4, not the Nuxt framework.
- Read official web documentation first, matching the installed version in the lockfiles. Inspect `node_modules` or Cargo registry/git sources only when documentation cannot resolve an implementation or version detail.
- Before adding or changing UI, inspect the Nuxt UI component catalog and verify props, slots, events, and examples in the relevant docs (`https://ui.nuxt.com/docs/components/<component>.md`). Check existing usage against the API rather than assuming it is correct.
- Prefer built-in components and composables over custom equivalents: investigate `UChatMessages`, `UChatPrompt`, `UChatReasoning`, `UChatTool`, dashboard layouts, forms, and overlays as appropriate. Apply the same check to other installed libraries and existing project components; correct misuse or unnecessary reimplementations within the task's scope, and extract reusable app components when no suitable built-in exists.

## Architecture and generated files

- Chat flows from `src/components/ChatView.vue` (`@ai-sdk/vue`) through `src/transport.ts`, which maps Tauri channel events to AI SDK chunks, into Rust commands and `src-tauri/src/ai`. Provider calls and persistence belong to the Rust backend; the webview CSP permits IPC, not arbitrary provider HTTP requests.
- Backend layout (`src-tauri/src`):
  - `commands/<feature>.rs`: the IPC commands, each owning its DTOs.
  - `db/models.rs` and `db/repo/<aggregate>.rs`: queries.
  - `ai/`: `provider` (rig connections), `chat_stream`, `notes`, `library` tools and `message_parts`.
  - `runs/`: shared cancel registry, stream events, the `execute` terminal-event wrapper and the cancellable `consume` loop used by chat and notes.
  - `text.rs`: shared string helpers.
  - `error.rs`: `AppError`, whose serialized `kind` the frontend matches in `KNOWN_KINDS` (`src/transport.ts`). Add new kinds on both sides.
- Messages persist as ordered `parts` (text, reasoning, tool) in one JSON column, and `MessageDto.parts` mirrors them; there are no separate content/reasoning columns. Note reasoning streams as `NoteEvent::ReasoningDelta` but is never persisted. A failed note stores its message in `Note.error`.
- The app is pre-release: no legacy or back-compat code (old payload formats, data importers, shims). Change the schema through a new migration instead.
- Register IPC commands in `specta_builder()` in `src-tauri/src/lib.rs`. `src/bindings.ts` is generated by Specta: after changing command signatures or exported types, run `cargo test --lib export_bindings -- --ignored` from `src-tauri`, then validate the frontend. A normal build alone does not regenerate these bindings; the debug export happens at app startup.
- Routes come from `src/pages` through `vue-router/vite`, using hash history in `src/router.ts`. Do not hand-edit generated `typed-router.d.ts`, `auto-imports.d.ts`, or `components.d.ts`; Vite plugins generate them.
- Tabs (`src/lib/tabs.ts` pure rules, `src/composables/useTabs.ts` route sync) support draft, chat, library and book kinds; there is no dashboard or pinned home tab. Routes are `/`, `/new/:draftId`, `/c/:id`, `/library`, `/books/:id`; `/` immediately becomes an empty chat draft, and closing the last tab leaves one. The tab bar's "+" opens a new chat. Draft chats have no DB row until their first message. Chat sessions (`useChatSessions.ts`) and note jobs (`useNoteJobs.ts`) live outside components so closing a tab never stops a stream; deleting the chat/book does. UI design rules live in `docs/DESIGN.md`.
- Library: PDF parsing and chapter splitting are entirely in Rust (`src-tauri/src/books`, lopdf 0.44): the PDF outline wins, then "Chapter N"-style headings, then 20-page chunks; no AI involved. Books, sections and notes are Toasty models; the PDF is copied to `<app_data>/books/<id>.pdf`. `BookReader.vue` lazy-loads `@embedpdf/viewer-vue`; Tauri's asset protocol serves only `$APPDATA/books/*`, and section clicks navigate the viewer to the section's start page. Extracted text remains the source for notes and chat tools. Note generation streams over `commands.generate_note` with a `Channel<NoteEvent>` and keeps partial output on cancel/failure. When the library has books, chats get library tools (`src-tauri/src/ai/library.rs`) to list, read and search them.
- Nuxt UI is wired through `@nuxt/ui/vite` in `vite.config.ts`, `@nuxt/ui/vue-plugin` in `src/main.ts`, and `UApp` in `src/App.vue`. Theme colors are configured in Vite; Tailwind 4 tokens and light/dark overrides live in `src/assets/main.css`. Nuxt UI components and app components are auto-imported: never import `U*` components by path.
- Markdown (chat, reasoning and notes) renders through `src/components/AppMarkdown.vue`, using comark 0.10 (`@comark/vue`). Chat-specific parts and source citations live in `ChatMessageContent.vue`. Library tools enforce the chosen chat scope in Rust; source access defaults to off.
  - Plugins live in `src/lib/markdown.ts`, in the order `@comark/plugin-shiki` → `@comark/plugin-katex` (`brackets: true`) → `security()`, which must stay last because it runs where it is listed.
  - Math also needs `:components="{ math: Math }"` on each `<Markdown>` and `@comark/plugin-katex/katex.css` in `main.ts`; KaTeX loads lazily.
  - The streaming caret is the `caret()` effect, since the old `caret` prop was removed.
  - The chat and notes prompts ask models for `$…$` / `$$…$$` LaTeX.
- Slash commands:
  - Rules: `src/lib/commands.ts` (pure: `COMMANDS`, `parseSlash`, `matchCommands`, `when` context).
  - Menu: `SlashCommandMenu.vue`, anchored to the prompt with a non-modal `UPopover` in `chat/ChatComposer.vue`.
  - A command is recognised only when the whole draft is `/word`. Unmatched text sends as a normal message.
  - UChatPrompt submits on Enter and blurs on Escape, so the menu intercepts its keys with `@keydown.capture` on a wrapper while open. `UCommandPalette` cannot be driven from the textarea, so the menu owns its active index.
  - To add a command, add it to `COMMANDS` with a `when` rule if needed, dispatch it in `executeCommand`, and test it in `commands.test.ts`. `useChatCommands.ts` manages menu matching and keyboard interaction.
- `/connect`, the empty-chat link and the model picker's connect button all open `ConnectWizard.vue` through `useConnectWizard().start(conversationId?)`.
  - The wizard is a `UModal` + `UStepper` (kind → details → model). Each step has string `value`s and `slot`s, and the root is `disabled` so only the guarded footer buttons move between steps.
  - Provider validation is shared with Settings as `validateProvider` in `src/lib/providers.ts`.
- SQLite/Toasty 0.12 stores `pippo.db` in Tauri's app data directory. Migrations are generated, never hand-written: after changing `src-tauri/src/db/models.rs`, run `toasty migrate generate --name <name>` from `src-tauri` (install once with `cargo install toasty-cli --no-default-features --features sqlite`; `Toasty.toml` sets the flavor). It diffs the models against the last snapshot and writes `toasty/migrations/NNNN_<name>.sql`, `toasty/snapshots/` and `toasty/history.toml`; commit all three. `toasty::embed_migrations!()` in `src-tauri/src/db/mod.rs` applies pending ones at startup. Never edit or drop a shipped migration; for data changes the generator cannot express, add a SQL file plus a `history.toml` entry and copy the previous snapshot under the new name. A test asserts the migrated schema equals `push_schema()`.
- API keys live in the OS keychain via `keyring-core` with per-platform stores (`src-tauri/src/secrets.rs`), never in the database. The default store is set once at startup.
- The schema drift test compares column/index metadata (`pragma_table_info`/`index_info`), not DDL text, because SQLite formats `ALTER TABLE` columns differently from `push_schema()`.
- The main window is created in Rust (`src-tauri/src/lib.rs`), with macOS native traffic lights and undecorated Windows/Linux windows; `tauri.conf.json` intentionally has an empty `windows` array. Native permissions live in `src-tauri/capabilities/default.json`.
