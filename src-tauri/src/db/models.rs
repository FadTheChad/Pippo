//! SQLite models. Timestamps are explicit Unix milliseconds.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type, toasty::Embed)]
#[serde(rename_all = "camelCase")]
#[column(rename_all = "camelCase", type = text)]
pub enum ProviderKind {
    Openai,
    Anthropic,
    Gemini,
    Openrouter,
    Ollama,
    Deepseek,
    OpenaiCompatible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, toasty::Embed)]
#[serde(rename_all = "camelCase")]
#[column(type = text)]
pub enum NoteStatus {
    Generating,
    Done,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, toasty::Embed)]
#[serde(rename_all = "camelCase")]
#[column(type = text)]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MessagePart {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    Tool {
        id: String,
        name: String,
        arguments: String,
        // A pending call has a null result; the field itself is always present.
        #[serde(deserialize_with = "Deserialize::deserialize")]
        #[specta(type = Option<String>)]
        result: Option<String>,
        is_error: bool,
    },
}

/// A named connection to an AI provider. The API key lives in the OS keychain.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Provider {
    /// UUID v4 string; also the keychain account.
    #[key]
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: Option<String>,
    pub created_at: i64,
}

/// Key/value app settings.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct AppSetting {
    #[key]
    pub key: String,
    pub value: String,
}

/// A chat conversation. Timestamps are unix milliseconds.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Conversation {
    /// UUID v4 string.
    #[key]
    pub id: String,
    pub title: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// Last model used; may point at a deleted provider.
    pub model_provider_id: Option<String>,
    pub model: Option<String>,
}

/// A persisted chat message belonging to a [`Conversation`].
#[derive(Debug, Clone, PartialEq, toasty::Model)]
#[unique(conversation_id, sequence)]
pub struct Message {
    /// UUID v4 string.
    #[key]
    pub id: String,
    #[index]
    pub conversation_id: String,
    pub role: MessageRole,
    #[column(type = text)]
    pub parts: toasty::Json<Vec<MessagePart>>,
    pub created_at: i64,
    /// Nullable only for the migration of existing rows.
    pub sequence: Option<i64>,
}

/// Inactive versions of the latest exchange. A swap changes both prompt and answer.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct ReplyVariant {
    #[key]
    pub id: String,
    #[index]
    pub conversation_id: String,
    #[index]
    pub user_id: String,
    pub user_text: String,
    #[column(type=text)]
    pub parts: toasty::Json<Vec<MessagePart>>,
    pub created_at: i64,
}

/// An imported PDF book; the file itself is kept at `<app_data>/books/<id>.pdf`.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Book {
    /// UUID v4 string.
    #[key]
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    /// Original file name, for display.
    pub file_name: String,
    pub page_count: i64,
    pub created_at: i64,
    /// Bumped when the book is opened, for "recent".
    pub updated_at: i64,
}

/// Byte offsets and 1-based PDF page numbers.
pub type PageStarts = Vec<(usize, usize)>;

/// A chapter (depth 0) or subsection (depth 1) of a [`Book`].
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct BookSection {
    /// UUID v4 string.
    #[key]
    pub id: String,
    #[index]
    pub book_id: String,
    pub parent_id: Option<String>,
    /// Global reading order within the book.
    pub position: i64,
    pub depth: i64,
    pub title: String,
    /// 1-based, inclusive.
    pub start_page: i64,
    pub end_page: i64,
    /// Only the section's own text; a parent's own text is the pages before its first child.
    pub text: String,
    pub char_count: i64,
    #[column(type=text)]
    pub page_starts: Option<toasty::Json<PageStarts>>,
}

/// AI-written study notes for a [`Book`].
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Note {
    /// UUID v4 string.
    #[key]
    pub id: String,
    #[index]
    pub book_id: String,
    pub title: String,
    /// Markdown.
    pub content: String,
    /// An empty selection denotes the whole book.
    #[column(type = text)]
    pub section_ids: toasty::Json<Vec<String>>,
    pub status: NoteStatus,
    pub model_provider_id: Option<String>,
    pub model: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub error: Option<String>,
    pub part_limit: Option<i64>,
    pub instructions: Option<String>,
}

/// Completed chunks kept until generation succeeds or the user edits the note.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
#[unique(note_id, position)]
pub struct NotePart {
    #[key]
    pub id: String,
    pub note_id: String,
    pub position: i64,
    pub content: String,
}
