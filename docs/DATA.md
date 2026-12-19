# Local data and model access

The application identifier is `com.fad.pippo`. Its application data directory normally lives below `$XDG_DATA_HOME` (default `~/.local/share`) on Linux, `~/Library/Application Support` on macOS, or `%APPDATA%` on Windows.

- `pippo.db` contains conversations, reply versions, provider profiles, extracted text, notes, instructions and completed generation checkpoints. Chat reasoning and tool outputs can be persisted. Note reasoning is transient.
- `books/` contains managed PDF copies. Deleting a book removes its copy, sections and notes, not the original. Existing conversations may still contain passages. Do not rename staging files while Pippo is running.
- The webview stores preferences, reading positions, source selections and unsaved note edits separately. Save edits explicitly before moving computers. Failed local storage writes can leave only an in-memory draft.
- Provider keys are in the operating system keychain. On Linux, unlock the desktop Secret Service collection before connecting. Check again in Settings → Providers after unlocking. Leaving the key field blank on an existing connection preserves the key unless you explicitly request removal.

## Backing up saved work

Quit Pippo completely. Copy the entire application data directory, including SQLite companion files and the books folder, to a private backup location. To restore on the same app version, quit first and keep the current directory as a separate backup before restoring the complete copy. Don't combine a database from one snapshot with PDFs from another. A database backup is not a keychain or webview profile backup. Re-enter provider keys where necessary. Export Markdown for portable notes or conversations.

## What goes to a model

Import, reading, manual editing, search and export work locally. Chat sends the prompt and a bounded history to the configured provider. Attaching a source sends an excerpt; a long source may not fit. Library access separately permits retrieval from selected books or all books. Off prevents new retrieval; it does not erase text already present in the conversation. Note generation sends selected text and instructions in parts. A locally configured endpoint and a remote provider have different data handling policies; check the endpoint before sending private material.
