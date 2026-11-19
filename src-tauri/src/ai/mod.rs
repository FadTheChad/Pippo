//! AI layer: provider connection, streaming and cancellation.

pub mod cancel;
pub mod events;
pub mod library;
pub mod notes;
pub mod provider;
pub mod record;
pub mod service;

pub use events::StreamEvent;
