//! In-memory folder capabilities. Tool calls can only prepare changes. Applying a
//! specific reviewed revision is a separate desktop command, never a Rig tool.
use super::project_files::{Folder, MAX_BYTES};
use crate::{
    db::repo::new_id,
    error::{AppError, AppResult},
    runs::CancelFlag,
};
use serde::Serialize;
use specta::Type;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::oneshot;

const MAX_CHANGES: usize = 12;
const MAX_SNAPSHOTS: usize = 32;

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProjectChange {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
    pub revision: String,
}
#[derive(Serialize, Type)]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub root: String,
    pub writable: bool,
}

struct Project {
    id: String,
    folder: Folder,
    root: PathBuf,
    state: Mutex<State>,
}
#[derive(Default)]
struct State {
    owner: Option<String>,
    writable: bool,
    revoked: bool,
    epoch: u64,
    // Key by the opaque revision, never by a model-supplied path or call id.
    pending: HashMap<String, Pending>,
}
struct Pending {
    change: ProjectChange,
    sender: oneshot::Sender<ReviewOutcome>,
    cancel: CancelFlag,
    closed: CancelFlag,
    reads: Arc<Mutex<HashMap<String, String>>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewOutcome {
    Applied,
    Declined,
    Conflict,
}
impl ReviewOutcome {
    pub(crate) fn status(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Declined => "declined",
            Self::Conflict => "conflict",
        }
    }
}
impl Project {
    fn info(&self, state: &State) -> ProjectInfo {
        ProjectInfo {
            id: self.id.clone(),
            root: self.root.to_string_lossy().into_owned(),
            name: self
                .root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            writable: state.writable,
        }
    }
}

#[derive(Default, Clone)]
pub struct Projects(Arc<Mutex<HashMap<String, Arc<Project>>>>);
fn invalid(message: &str) -> AppError {
    AppError::Invalid(message.into())
}
fn disconnected() -> AppError {
    invalid("Project disconnected. Attach the folder again.")
}
impl Projects {
    pub(crate) fn attach(&self, root: PathBuf, context: &str) -> AppResult<ProjectInfo> {
        if root.parent().is_none() || !root.is_absolute() {
            return Err(invalid("Select a project folder, not an entire drive."));
        }
        let folder = Folder::open(root.clone())?;
        let state = State {
            owner: (!context.starts_with("new:")).then(|| context.to_owned()),
            ..State::default()
        };
        let project = Project {
            id: new_id(),
            folder,
            root,
            state: Mutex::new(state),
        };
        let info = project.info(&project.state.lock().unwrap());
        let mut projects = self.0.lock().unwrap();
        if projects.len() >= 32 {
            return Err(invalid(
                "Disconnect an unused project before attaching another.",
            ));
        }
        projects.insert(info.id.clone(), Arc::new(project));
        Ok(info)
    }
    fn find(&self, id: &str) -> AppResult<Arc<Project>> {
        self.0
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(disconnected)
    }
    pub(crate) fn access(&self, id: &str, writable: bool) -> AppResult<ProjectInfo> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked {
            return Err(disconnected());
        }
        if state.writable != writable {
            state.epoch += 1;
            state.writable = writable;
            // Dropping the senders wakes all the affected tools with a conflict.
            state.pending.clear();
        }
        Ok(project.info(&state))
    }
    pub(crate) fn disconnect(&self, id: &str) {
        let project = self.0.lock().unwrap().remove(id);
        if let Some(project) = project {
            let mut state = project.state.lock().unwrap();
            state.revoked = true;
            state.pending.clear();
        }
    }
    pub(crate) fn forget(&self, owner: &str) {
        self.0.lock().unwrap().retain(|_, project| {
            let mut state = project.state.lock().unwrap();
            if state.owner.as_deref() == Some(owner) {
                state.revoked = true;
                state.pending.clear();
                false
            } else {
                true
            }
        });
    }
    pub(crate) fn grant(&self, id: &str, owner: &str, cancel: CancelFlag) -> AppResult<Grant> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked || state.owner.get_or_insert_with(|| owner.to_owned()) != owner {
            return Err(disconnected());
        }
        let epoch = state.epoch;
        let writable = state.writable;
        drop(state);
        Ok(Grant {
            project,
            cancel,
            epoch,
            writable,
            closed: CancelFlag::default(),
            reads: Default::default(),
        })
    }
    pub(crate) fn resolve(&self, id: &str, revision: &str, apply: bool) -> AppResult<()> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked || !state.writable {
            return Err(disconnected());
        }
        let pending = state
            .pending
            .remove(revision)
            .ok_or_else(|| invalid("This proposal is no longer awaiting review."))?;
        if pending.cancel.is_cancelled()
            || pending.closed.is_cancelled()
            || pending.sender.is_closed()
        {
            return Err(invalid("This review has ended."));
        }
        // Serialize the permission check and the compare-and-replace with revocation.
        // A failed write consumes this revision too: wake Rig AND return the IPC error.
        let change = pending.change;
        let result = if apply {
            let result =
                project
                    .folder
                    .apply(&change.path, change.before.as_deref(), &change.after);
            pending.reads.lock().unwrap().remove(&change.path);
            result.map(|()| ReviewOutcome::Applied)
        } else {
            Ok(ReviewOutcome::Declined)
        };
        drop(state);
        let outcome = result.as_ref().copied().unwrap_or(ReviewOutcome::Conflict);
        let _ = pending.sender.send(outcome);
        result.map(|_| ())
    }
}

/// A cloneable per-turn view. An earlier turn's read cannot authorize an overwrite.
#[derive(Clone)]
pub(crate) struct Grant {
    project: Arc<Project>,
    cancel: CancelFlag,
    epoch: u64,
    writable: bool,
    closed: CancelFlag,
    reads: Arc<Mutex<HashMap<String, String>>>,
}

/// Owned by the stream, not the agent. Even tools outliving a failed stream lose access.
pub(crate) struct ReviewScope(Grant);
impl ReviewScope {
    pub(crate) async fn channel_closed(&self) {
        self.0.closed.cancelled().await;
    }
}
impl Drop for ReviewScope {
    fn drop(&mut self) {
        self.0.closed.cancel();
        let mut state = self.0.project.state.lock().unwrap();
        state.pending.retain(|_, p| !p.closed.is_cancelled());
    }
}

/// Also retract the individual revision if a tool future is dropped or IPC fails.
struct ReviewGuard<'a> {
    project: &'a Project,
    revision: String,
}
impl Drop for ReviewGuard<'_> {
    fn drop(&mut self) {
        self.project
            .state
            .lock()
            .unwrap()
            .pending
            .remove(&self.revision);
    }
}

impl Grant {
    pub(crate) fn writable(&self) -> bool {
        self.writable
    }

    pub(crate) fn review_scope(&self) -> ReviewScope {
        ReviewScope(self.clone())
    }

    pub(crate) async fn review(
        &self,
        change: ProjectChange,
        send: impl FnOnce(ProjectChange) -> AppResult<()>,
    ) -> AppResult<ReviewOutcome> {
        let (sender, receiver) = oneshot::channel();
        {
            let mut state = self.state()?;
            if !state.writable {
                return Err(invalid("This project is read-only."));
            }
            if state.pending.len() >= MAX_CHANGES {
                return Err(invalid("Review pending changes first."));
            }
            // Parallel calls must never build on an unapproved edit or silently replace it.
            if state.pending.values().any(|p| p.change.path == change.path) {
                return Err(invalid("This file is already awaiting review."));
            }
            state.pending.insert(
                change.revision.clone(),
                Pending {
                    change: change.clone(),
                    sender,
                    cancel: self.cancel.clone(),
                    closed: self.closed.clone(),
                    reads: self.reads.clone(),
                },
            );
        }
        let _guard = ReviewGuard {
            project: &self.project,
            revision: change.revision.clone(),
        };
        // Register before sending: the user may respond before send returns.
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => Err(invalid("Project review cancelled.")),
            () = self.closed.cancelled() => Err(disconnected()),
            result = async {
                if let Err(error) = send(change) {
                    // Rig can consume tool errors and continue waiting for sibling calls.
                    // The review channel belongs to the whole turn, so stop them all.
                    self.closed.cancel();
                    return Err(error);
                }
                Ok(receiver.await.unwrap_or(ReviewOutcome::Conflict))
            } => result,
        }
    }

    fn state(&self) -> AppResult<std::sync::MutexGuard<'_, State>> {
        let state = self.project.state.lock().unwrap();
        if state.revoked
            || state.epoch != self.epoch
            || self.cancel.is_cancelled()
            || self.closed.is_cancelled()
        {
            return Err(disconnected());
        }
        Ok(state)
    }
    pub(crate) fn list(&self, dir: &str) -> AppResult<Vec<String>> {
        drop(self.state()?);
        let names = self.project.folder.list(dir)?;
        drop(self.state()?);
        Ok(names)
    }
    pub(crate) fn read(&self, path: &str) -> AppResult<String> {
        drop(self.state()?);
        let body = self.project.folder.read(path)?;
        drop(self.state()?);
        if self.writable {
            let mut reads = self.reads.lock().unwrap();
            if reads.len() >= MAX_SNAPSHOTS && !reads.contains_key(path) {
                return Err(invalid("Read limit reached. Start a new turn."));
            }
            reads.insert(path.into(), body.clone());
        }
        Ok(body)
    }
    pub(crate) fn propose(&self, path: &str, content: String) -> AppResult<ProjectChange> {
        self.prepare(path, |_| Ok(content))
    }
    pub(crate) fn edit(&self, path: &str, old: &str, new: &str) -> AppResult<ProjectChange> {
        self.prepare(path, |base| {
            let text = base.ok_or_else(|| invalid("Read the existing file before editing it."))?;
            // Forward and reverse searches must agree even for overlapping matches.
            if old.is_empty()
                || !matches!(text.find(old), Some(first) if Some(first)==text.rfind(old))
            {
                return Err(invalid("Provide an exact, unique passage to replace."));
            }
            Ok(text.replacen(old, new, 1))
        })
    }
    // Blocking work only constructs a value. If the stream dies while this runs,
    // the worker cannot publish an orphaned proposal.
    fn prepare(
        &self,
        path: &str,
        build: impl FnOnce(Option<&str>) -> AppResult<String>,
    ) -> AppResult<ProjectChange> {
        drop(self.state()?);
        if !self.writable {
            return Err(invalid("This project is read-only."));
        }
        let before = self.reads.lock().unwrap().get(path).cloned();
        if before.is_none() {
            self.project.folder.check_new(path)?;
        }
        let base = before.as_deref();
        let after = build(base)?;
        if after.len() > MAX_BYTES || after.contains('\0') {
            return Err(invalid(
                "Propose a smaller UTF-8 text file without NUL bytes.",
            ));
        }
        if Some(after.as_str()) == base {
            return Err(invalid("The proposed change has no effect."));
        }
        Ok(ProjectChange {
            path: path.into(),
            before,
            after,
            revision: new_id(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn writable() -> (tempfile::TempDir, Projects, Grant) {
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let id = projects.attach(dir.path().to_owned(), "new:d").unwrap().id;
        let reader = projects.grant(&id, "chat", CancelFlag::default()).unwrap();
        assert!(reader.propose("new.md", "abc".into()).is_err());
        assert!(projects.grant(&id, "other", CancelFlag::default()).is_err());
        let info = projects.access(&id, true).unwrap();
        assert!(serde_json::to_value(info).unwrap().get("changes").is_none());
        assert!(reader.list("").is_err());
        let grant = projects.grant(&id, "chat", CancelFlag::default()).unwrap();
        (dir, projects, grant)
    }

    async fn start(
        grant: &Grant,
        change: ProjectChange,
    ) -> tokio::task::JoinHandle<AppResult<ReviewOutcome>> {
        let grant = grant.clone();
        let (sent, received) = oneshot::channel();
        let task = tokio::spawn(async move {
            grant
                .review(change, |preview| {
                    sent.send(preview).map_err(|_| AppError::ChannelClosed)
                })
                .await
        });
        received.await.unwrap();
        assert!(!task.is_finished());
        task
    }

    #[tokio::test]
    async fn approval_is_bound_to_exact_revision_and_original_bytes() {
        let (dir, projects, grant) = writable();
        let id = &grant.project.id;
        let file = dir.path().join("story.md");
        fs::write(&file, "one one two").unwrap();
        assert!(grant.propose("story.md", "blind overwrite".into()).is_err());
        assert_eq!(grant.read("story.md").unwrap(), "one one two");
        assert!(grant.edit("story.md", "one", "3").is_err());
        std::fs::write(dir.path().join("overlap.md"), "aaa").unwrap();
        grant.read("overlap.md").unwrap();
        assert!(grant.edit("overlap.md", "aa", "b").is_err());
        let first = grant.edit("story.md", "two", "three").unwrap();
        let stale = first.revision.clone();
        let task = start(&grant, first).await;
        let second = grant.edit("story.md", "two", "four").unwrap();
        assert!(grant
            .review(second, |_| panic!("duplicate preview"))
            .await
            .is_err());
        projects.resolve(id, &stale, false).unwrap();
        assert_eq!(task.await.unwrap().unwrap(), ReviewOutcome::Declined);
        assert_eq!(fs::read_to_string(&file).unwrap(), "one one two");

        let second = grant.edit("story.md", "two", "four").unwrap();
        let revision = second.revision.clone();
        let task = start(&grant, second).await;
        assert!(projects.resolve(id, &stale, true).is_err());
        fs::write(&file, "user edit").unwrap();
        assert!(projects.resolve(id, &revision, true).is_err());
        assert_eq!(task.await.unwrap().unwrap(), ReviewOutcome::Conflict);
        assert!(projects.resolve(id, &revision, false).is_err());
        assert_eq!(grant.read("story.md").unwrap(), "user edit");
        let third = grant.edit("story.md", "edit", "revision").unwrap();
        let outcome = grant
            .review(third, |change| {
                assert_eq!(change.before.as_deref(), Some("user edit"));
                projects.resolve(id, &change.revision, true)
            })
            .await
            .unwrap();
        assert_eq!(outcome, ReviewOutcome::Applied);
        assert_eq!(fs::read_to_string(&file).unwrap(), "user revision");
    }

    #[tokio::test]
    async fn concurrent_reviews_resolve_independently_in_reverse_order() {
        let (dir, projects, grant) = writable();
        let id = &grant.project.id;
        let a = grant.propose("one.txt", "one".into()).unwrap();
        let b = grant.propose("two.txt", "two".into()).unwrap();
        let revisions = (a.revision.clone(), b.revision.clone());
        let first = start(&grant, a).await;
        let second = start(&grant, b).await;
        assert!(!dir.path().join("two.txt").exists());
        projects.resolve(id, &revisions.1, true).unwrap();
        assert_eq!(second.await.unwrap().unwrap(), ReviewOutcome::Applied);
        assert_eq!(grant.read("two.txt").unwrap(), "two");
        assert!(!first.is_finished());
        projects.resolve(id, &revisions.0, false).unwrap();
        assert_eq!(first.await.unwrap().unwrap(), ReviewOutcome::Declined);
        assert!(!dir.path().join("one.txt").exists());
    }

    #[tokio::test]
    async fn abandoned_or_revoked_reviews_cannot_be_applied() {
        for reason in ["cancel", "stream", "task", "access", "disconnect", "forget"] {
            let (dir, projects, grant) = writable();
            let id = &grant.project.id;
            let scope = grant.review_scope();
            let change = grant.propose("one.txt", "one".into()).unwrap();
            let revision = change.revision.clone();
            let task = start(&grant, change).await;
            match reason {
                "cancel" => grant.cancel.cancel(),
                "stream" => drop(scope),
                "task" => task.abort(),
                "access" => {
                    projects.access(id, false).unwrap();
                }
                "disconnect" => projects.disconnect(id),
                _ => projects.forget("chat"),
            }
            if reason != "task" {
                assert!(projects.resolve(id, &revision, true).is_err());
                assert!(grant.list("").is_err());
            }
            match task.await {
                Ok(Ok(outcome)) => assert_eq!(outcome, ReviewOutcome::Conflict),
                Ok(Err(_)) => assert!(matches!(reason, "cancel" | "stream")),
                Err(err) => assert!(reason == "task" && err.is_cancelled()),
            }
            assert!(grant.project.state.lock().unwrap().pending.is_empty());
            assert!(projects.resolve(id, &revision, true).is_err());
            assert!(!dir.path().join("one.txt").exists());
        }
    }

    #[tokio::test]
    async fn failed_send_also_closes_sibling_reviews() {
        let (dir, projects, grant) = writable();
        let scope = grant.review_scope();
        let first = grant.propose("one.txt", "one".into()).unwrap();
        let revision = first.revision.clone();
        let waiting = start(&grant, first).await;
        let second = grant.propose("two.txt", "two".into()).unwrap();
        let result = grant.review(second, |_| Err(AppError::ChannelClosed)).await;
        assert!(matches!(result, Err(AppError::ChannelClosed)));
        scope.channel_closed().await;
        assert!(projects
            .resolve(&grant.project.id, &revision, true)
            .is_err());
        assert!(waiting.await.unwrap().is_err());
        assert!(grant.project.state.lock().unwrap().pending.is_empty());
        assert!(!dir.path().join("one.txt").exists());
    }
}
