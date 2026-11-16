//! Database models.

/// The single active AI provider configuration.
#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct AiConfig {
    #[key]
    #[auto]
    pub id: u64,

    /// rig model reference, e.g. `openai/gpt-5.5` or `anthropic/claude-sonnet-5-5`.
    pub model: String,
    pub api_key: String,
    /// Optional override for proxies / OpenAI-compatible servers (LM Studio, vLLM...).
    pub base_url: Option<String>,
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
