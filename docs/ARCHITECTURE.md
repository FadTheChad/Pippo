# Application map

## Window and routes

Rust creates one main window after migrations and staged-file recovery. Vue mounts a dashboard shell with hash history. Tab rules are pure; route synchronization retains chat sessions. Closing a tab is navigation, not cancellation. Deleting the owning entity cancels its run. The library tracks reader state per book; a loaded reader stays in the document while switching between source and notes within its workspace. Split view is opt-in and width dependent. Leaving the book releases its viewer.

## Requests

The webview invokes typed Specta commands. Rust resolves the provider profile and OS keychain, enforces source scope and budgets, and persists the result. Tauri channels deliver ordered events. The chat adapter maps these to AI SDK chunks. Retry state belongs to the failed attempt, not simply the last question in history. A replacement becomes authoritative only after a successful database transaction.

Notes use a separate event channel and one job per book. Completed parts are checkpoints. Resume uses the original provider, model, instructions and part limit and replaces the unfinished part. Editing and saving commits the result as a finished note. Manual notes need a book but no provider. Markdown is canonical: rich text must round-trip through its parser before it is allowed to edit an existing note.

## Project tools

Project chats use the input space left after the prompt and retained exchanges for file and library results. Serialized code size is estimated at two bytes per token; this is not provider usage. Reads prefer a complete small file, otherwise leave room for a continuation or search. Writable turns reserve room for the review receipt. Project tools give Rig the same actionable validation failures shown in chat. Only deliberately public failures survive in tool history; rejected code and raw system diagnostics do not.

A native picker creates an opaque session grant. Draft promotion binds the selected folder to the conversation before the first send. Rust restores saved folder settings with a fresh handle after checking directory identity. Each turn snapshots permissions and keeps its own read set. Project and library tools share a serialized-result budget. Read-only folders cannot be changed. Auto-apply writes immediately. In review mode, proposals pause the tool call while the chat shows the diff. Only a decision on that exact revision can approve a pending proposal. The filesystem layer checks the original text before replacement. The tool returns the outcome to the model within the same turn. Applied code is retained in local message parts. Later project turns get only action summaries, never replayed raw tool payloads.

The slider uses the selected model's native Rig levels. When none are available, the backend offers the full effort range and flags it as unverified, regardless of provider. Auto leaves the builder unchanged.

## Document decisions

PDFium in EmbedPDF displays the local PDF; lopdf extracts searchable text. These are different paths. Text extraction cannot reconstruct every visual layout and does not OCR scanned pages. Source page ranges are derived from the extracted text map, not invented by the model.

The optional Cargo feature `pdf-export` owns Typst, MiTeX and the bundled export fonts. The full build shares layout between SVG preview and PDF output. Native HTML printing has different APIs on WebKitGTK, WKWebView and WebView2; do not replace direct export with a print dialog or bitmap pages. Require searchable text, accurate pagination, page numbers, multilingual math and code fixtures, and direct offline saving before switching renderers. The lean build excludes this feature and offers Markdown export only. Generate bindings only from the full build.
