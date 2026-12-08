//! One error type for everything that crosses the IPC boundary.

use serde::Serialize;
use specta::Type;

#[derive(Debug, thiserror::Error, Serialize, Type)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum AppError {
    /// No AI provider has been configured yet.
    #[error("AI is not configured yet. Add a provider, model and API key in settings.")]
    NotConfigured,
    #[error("database error: {0}")]
    Database(String),
    #[error("keychain error: {0}")]
    Keychain(String),
    #[error("I/O error: {0}")]
    Io(String),
    #[error("provider error: {0}")]
    Provider(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0} not found")]
    NotFound(String),
    #[error("the frontend channel closed")]
    ChannelClosed,
}

impl AppError {
    /// Stable machine-readable discriminant, same as the serialized `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NotConfigured => "notConfigured",
            Self::Database(_) => "database",
            Self::Keychain(_) => "keychain",
            Self::Io(_) => "io",
            Self::Provider(_) => "provider",
            Self::Invalid(_) => "invalid",
            Self::NotFound(_) => "notFound",
            Self::ChannelClosed => "channelClosed",
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;

impl From<toasty::Error> for AppError {
    fn from(err: toasty::Error) -> Self {
        Self::Database(err.to_string())
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}
