//! Request lifetimes shared by chat and study-note generation.

mod cancel;
mod events;

pub use cancel::{CancelFlag, CancelRegistry};
pub use events::{FinalEvent, NoteEvent, StreamEvent};

use crate::error::{AppError, AppResult};
use futures::{Stream, StreamExt};
use std::{fmt::Display, future::Future};
use tauri::ipc::{Channel, IpcResponse};

/// Captured when generation ends, before asynchronous persistence; a late cancel
/// cannot change a completed note's terminal event into a cancelled one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Done,
    Cancelled,
}

pub async fn execute<E, F>(
    registration: cancel::Registration<'_>,
    channel: &Channel<E>,
    run: impl FnOnce(CancelFlag) -> F,
) -> AppResult<()>
where
    E: IpcResponse + From<FinalEvent>,
    F: Future<Output = AppResult<Completion>>,
{
    let result = run(registration.flag.clone()).await;
    let event = match &result {
        Ok(Completion::Done) => FinalEvent::Done,
        Ok(Completion::Cancelled) => FinalEvent::Cancelled,
        Err(error) => FinalEvent::Error {
            kind: error.kind().into(),
            message: error.to_string(),
        },
    };
    drop(registration);
    let _ = channel.send(event.into());
    result.map(|_| ())
}

/// Drop even a stalled provider stream immediately on cancellation.
pub async fn consume<T, E: Display>(
    cancel: &CancelFlag,
    stream: impl Stream<Item = Result<T, E>>,
    mut on_item: impl FnMut(T) -> AppResult<()>,
) -> AppResult<Completion> {
    tokio::pin!(stream);
    let stopped = cancel.cancelled();
    tokio::pin!(stopped);
    loop {
        tokio::select! {
            biased;
            () = &mut stopped => return Ok(Completion::Cancelled),
            item = stream.next() => match item {
                None => return Ok(Completion::Done),
                Some(Ok(item)) => on_item(item)?,
                Some(Err(error)) => return Err(AppError::Provider(error.to_string())),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream;

    #[tokio::test]
    async fn cancelling_after_one_item_keeps_partial_output() {
        let cancel = CancelFlag::default();
        let mut parts = Vec::new();
        let outcome = consume(
            &cancel,
            stream::iter([Ok::<_, &str>("first"), Ok("second")]),
            |part| {
                parts.push(part);
                cancel.cancel();
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(parts, ["first"]);
        assert_eq!(outcome, Completion::Cancelled);
    }

    #[tokio::test]
    async fn provider_failure_preserves_forwarded_items() {
        let mut parts = Vec::new();
        let result = consume(
            &CancelFlag::default(),
            stream::iter([Ok("first"), Err("offline")]),
            |part| {
                parts.push(part);
                Ok(())
            },
        )
        .await;
        assert_eq!(parts, ["first"]);
        assert!(matches!(result, Err(AppError::Provider(e)) if e == "offline"));
    }
}
