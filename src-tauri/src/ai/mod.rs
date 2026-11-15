//! AI layer: provider connection, tools, streaming and cancellation.

pub mod cancel;
pub mod events;
pub mod provider;
pub mod record;
pub mod service;
pub mod tools;

pub use events::StreamEvent;
pub use service::AiService;
