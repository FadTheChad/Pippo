//! Database models. The schema itself lives in `migrations/*.sql`.

/// A named connection to an AI provider. The API key lives in the OS keychain.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Provider {
    /// UUID v4 string; also the keychain account.
    #[key]
    pub id: String,
    /// Serialized [`crate::ai::provider::ProviderKind`].
    pub kind: String,
    pub name: String,
    pub base_url: Option<String>,
    pub created_at: i64,
    /// Key carried over from the pre-keychain schema; moved to the keychain at startup.
    pub legacy_api_key: Option<String>,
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
pub struct StoredMessage {
    /// UUID v4 string.
    #[key]
    pub id: String,
    #[index]
    pub conversation_id: String,
    /// `"user"` or `"assistant"`.
    pub role: String,
    pub content: String,
    pub reasoning: Option<String>,
    /// Legacy: JSON array of `{id,name,arguments,result,isError}` tool parts.
    /// Current: `{"version":1,"parts":[...]}` with ordered text/reasoning/tool parts.
    pub tool_calls: Option<String>,
    pub created_at: i64,
}
