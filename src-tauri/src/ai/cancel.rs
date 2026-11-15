//! Cooperative cancellation of running streams.

use rig::agent::{
    AgentHook, CompletionCallAction, CompletionCallEvent, HookContext, ObservationAction,
    TextDelta,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const REASON: &str = "cancelled by user";

/// Shared flag checked by [`CancelHook`].
#[derive(Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Stops the agent run at the next text delta / model call once flagged.
#[derive(Clone)]
pub struct CancelHook(pub CancelFlag);

impl AgentHook for CancelHook {
    async fn on_text_delta(&self, _: &HookContext, _: TextDelta<'_>) -> ObservationAction {
        if self.0.is_cancelled() {
            ObservationAction::stop(REASON)
        } else {
            ObservationAction::continue_run()
        }
    }

    async fn on_completion_call(
        &self,
        _: &HookContext,
        _: CompletionCallEvent<'_>,
    ) -> CompletionCallAction {
        if self.0.is_cancelled() {
            CompletionCallAction::stop(REASON)
        } else {
            CompletionCallAction::continue_run()
        }
    }
}

/// Running requests by id, so `cancel_message` can find them.
#[derive(Default)]
pub struct CancelRegistry(Mutex<HashMap<String, CancelFlag>>);

impl CancelRegistry {
    pub fn register(&self, id: &str) -> CancelFlag {
        let flag = CancelFlag::default();
        self.lock().insert(id.to_owned(), flag.clone());
        flag
    }

    pub fn cancel(&self, id: &str) {
        if let Some(flag) = self.lock().get(id) {
            flag.cancel();
        }
    }

    pub fn remove(&self, id: &str) {
        self.lock().remove(id);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, CancelFlag>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
