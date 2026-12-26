# Local data and model access

The application identifier is `com.fad.pippo`. Its application data directory normally lives below `$XDG_DATA_HOME` (default `~/.local/share`) on Linux, `~/Library/Application Support` on macOS, or `%APPDATA%` on Windows.

- `pippo.db` contains conversations, reply versions, provider profiles, extracted text, notes, instructions and completed generation checkpoints. Chat reasoning and tool outputs can be persisted. Note reasoning is transient.
- `books/` contains managed PDF copies. Deleting a book removes its copy, sections and notes, not the original. Existing conversations may still contain passages. Do not rename staging files while Pippo is running.
- The webview stores preferences, reading positions, source selections, per-chat thinking choices, unsent prompts and failed attempts in saved conversations, and unsaved note edits separately. A new chat with writing or context stays open when you navigate elsewhere. Until the first send, discarding its tab or quitting loses the draft. Save edits explicitly before moving computers. If a draft or generated result is only in memory, retry saving or copy it before quitting.
- Provider keys are in the operating system keychain. On Linux, unlock the desktop Secret Service collection before connecting. Check again in Settings → Providers after unlocking. Leaving the key field blank on an existing connection preserves the key unless you explicitly request removal.

## Project folders

A native folder selection gives one chat access to eligible files in that folder. Saved chats keep the path, folder identity and editing and auto-apply settings in SQLite. Reopening the chat checks the folder before granting access. Disconnect to forget the folder. Tool requests may send relative names, search results and file text to the provider.

Local chat history stores the pages returned by file reads, searches and directory listings, including relative paths and search terms. It also keeps decisions, writes and edits with nearby lines. Pending and declined proposals do not save their proposed code. Later project turns receive short action summaries, not historical file snapshots. Prompts and answers may still quote file contents. Disconnecting does not delete chat history or retract previously shared information. Keep sensitive material outside the folder; filename filters cannot identify every private file. Recursive searches and glob results can include names and excerpts from multiple files. Rules in the selected folder’s `.gitignore` files are used locally for filtering. Search hits alone do not authorize edits.

With editing enabled, auto-apply writes changes immediately, including while another tab is open. In review mode proposed content is held in memory, not written into the project until you apply it. Restarting loses pending proposals. Closing a saved chat tab does not stop its background work; disconnect explicitly to revoke access. Closing an unsent draft drops the selection. File tools accept UTF-8 text up to 256 KiB per file, not linked files or hidden paths. Review each target path and diff before applying, especially in repositories with automatic build or reload steps.

## Backing up saved work

Quit Pippo completely. Copy the entire application data directory, including SQLite companion files and the books folder, to a private backup location. To restore on the same app version, quit first and keep the current directory as a separate backup before restoring the complete copy. Don't combine a database from one snapshot with PDFs from another. A database backup is not a keychain or webview profile backup. Re-enter provider keys where necessary. Export Markdown for portable notes or conversations.

## What goes to a model

Import, reading, manual editing, search and export work locally. Chat sends the prompt and a bounded history to the configured provider. Attaching a source sends an excerpt; a long source may not fit. Library access separately permits retrieval from selected books or all books. Off prevents new retrieval; it does not erase text already present in the conversation. Note generation sends selected text and instructions in parts. A locally configured endpoint and a remote provider have different data handling policies; check the endpoint before sending private material.
