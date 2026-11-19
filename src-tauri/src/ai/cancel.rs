//! Cooperative cancellation of running streams.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::watch;

/// One run's cancellation signal. Clones share the same state.
#[derive(Clone)]
pub struct CancelFlag(Arc<watch::Sender<bool>>);

impl Default for CancelFlag {
    fn default() -> Self {
        Self(Arc::new(watch::Sender::new(false)))
    }
}

impl CancelFlag {
    pub fn cancel(&self) {
        self.0.send_replace(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    /// Resolves once [`cancel`](Self::cancel) has been called, immediately if it already was.
    pub async fn cancelled(&self) {
        let mut rx = self.0.subscribe();
        // The sender lives in `self`, so the channel cannot close while we wait.
        let _ = rx.wait_for(|cancelled| *cancelled).await;
    }
}

/// Running requests by id, so `cancel_message` can find them.
#[derive(Default)]
pub struct CancelRegistry(Mutex<HashMap<String, CancelFlag>>);

impl CancelRegistry {
    /// Registers a run; the returned guard unregisters it when dropped, including on panic.
    pub fn register(&self, id: &str) -> Registration<'_> {
        let flag = CancelFlag::default();
        self.lock().insert(id.to_owned(), flag.clone());
        Registration {
            registry: self,
            id: id.to_owned(),
            flag,
        }
    }

    pub fn cancel(&self, id: &str) {
        if let Some(flag) = self.lock().get(id) {
            flag.cancel();
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, CancelFlag>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Registration<'a> {
    registry: &'a CancelRegistry,
    id: String,
    pub flag: CancelFlag,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.registry.lock().remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_wakes_a_waiting_run_and_unregisters_on_drop() {
        let registry = CancelRegistry::default();
        let run = registry.register("r1");
        let flag = run.flag.clone();
        let waiter = tokio::spawn(async move { flag.cancelled().await });

        registry.cancel("r1");
        waiter.await.unwrap();
        assert!(run.flag.is_cancelled());

        drop(run);
        assert!(registry.lock().is_empty());
    }

    #[tokio::test]
    async fn cancelled_resolves_immediately_when_already_cancelled() {
        let flag = CancelFlag::default();
        flag.cancel();
        flag.cancelled().await;
    }
}
