//! In-memory folder capabilities. Only a writable grant can apply a revision,
//! automatically or after a decision on the exact pending change.
use super::project_files::{Folder, FolderIdentity, MAX_BYTES};
use super::project_tools::AppliedEdits;
use crate::{
    db::repo::new_id,
    error::{AppError, AppResult},
    runs::CancelFlag,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::oneshot;

const MAX_CHANGES: usize = 12;
const MAX_SNAPSHOTS: usize = 32;
// A bounded recency queue protects memory without making long turns unreadable.
// Evicted files must be read again before an edit can be proposed.
#[derive(Default)]
struct Snapshots(VecDeque<(String, String)>);
impl Snapshots {
    fn remove(&mut self, path: &str) {
        if let Some(i) = self.0.iter().position(|(key, _)| key == path) {
            self.0.remove(i);
        }
    }
    fn insert(&mut self, path: &str, text: String) {
        self.remove(path);
        if self.0.len() == MAX_SNAPSHOTS {
            self.0.pop_front();
        }
        self.0.push_back((path.into(), text));
    }
    fn get(&self, path: &str) -> Option<&String> {
        self.0
            .iter()
            .find(|(key, _)| key == path)
            .map(|(_, body)| body)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replacement {
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProjectChange {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
    pub revision: String,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAccess {
    pub writable: bool,
    // A missing permission must never remove an existing review requirement.
    #[serde(default)]
    pub auto_apply: bool,
}
#[derive(Serialize, Type)]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub root: String,
    pub access: ProjectAccess,
}

// Only the native folder choice and mode are durable. Handles, review state and
// opaque project ids are deliberately not part of the bookmark.
#[derive(Serialize, Deserialize)]
struct Bookmark<P> {
    root: P,
    identity: FolderIdentity,
    #[serde(flatten)]
    access: ProjectAccess,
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
    provisional: bool,
    access: ProjectAccess,
    revoked: bool,
    epoch: u64,
    // Key by the opaque revision, never by a model-supplied path or call id.
    pending: HashMap<String, Pending>,
}
struct Pending {
    change: ProjectChange,
    edit: Option<serde_json::Value>,
    applied: AppliedEdits,
    sender: oneshot::Sender<AppResult<ReviewOutcome>>,
    cancel: CancelFlag,
    closed: CancelFlag,
    reads: Arc<Mutex<Snapshots>>,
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
    fn apply(
        &self,
        state: &State,
        change: ProjectChange,
        edit: Option<serde_json::Value>,
        reads: &Mutex<Snapshots>,
        applied: &AppliedEdits,
    ) -> AppResult<Receipt> {
        let owner = state.owner.clone().ok_or_else(disconnected)?;
        let result = self
            .folder
            .apply(&change.path, change.before.as_deref(), &change.after);
        reads.lock().unwrap().remove(&change.path);
        result?;
        // Publish before releasing the state lock, even if the stream ends mid-batch.
        Ok((owner, applied.record(change, edit)))
    }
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
            access: state.access,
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
// Serialize permission changes, deletion and finalizing a reply with the file + receipt handoff.
pub(crate) static BOOKMARKS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

type Receipt = (String, crate::db::models::MessagePart);

pub(crate) async fn commit_change(
    db: &toasty::Db,
    write: impl FnOnce() -> AppResult<Option<Receipt>> + Send + 'static,
) -> AppResult<()> {
    let _guard = BOOKMARKS.lock().await;
    let applied = tokio::task::spawn_blocking(write)
        .await
        .map_err(|e| AppError::Io(e.to_string()))??;
    if let Some((chat, receipt)) = applied {
        crate::db::repo::record_project_change(db, &chat, receipt)
            .await
            .map_err(|e| {
                AppError::Database(format!(
                    "The change was applied, but its chat record could not be saved: {e}"
                ))
            })?;
    }
    Ok(())
}
impl Projects {
    pub(crate) fn attach(&self, root: PathBuf, context: &str) -> AppResult<ProjectInfo> {
        if root.parent().is_none() || !root.is_absolute() {
            return Err(invalid("Select a project folder, not an entire drive."));
        }
        let folder = Folder::open(&root)?;
        self.register(
            root,
            folder,
            (!context.starts_with("new:")).then(|| context.to_owned()),
            ProjectAccess {
                writable: false,
                auto_apply: true,
            },
        )
    }

    pub(crate) fn reopen(&self, raw: &str, owner: String) -> AppResult<ProjectInfo> {
        let saved: Bookmark<PathBuf> = serde_json::from_str(raw)
            .map_err(|_| invalid("The saved folder is invalid. Select it again."))?;
        let folder = Folder::open(&saved.root)?;
        if folder.identity != saved.identity {
            return Err(invalid(
                "The saved folder has changed. Select it again to allow access.",
            ));
        }
        self.register(saved.root, folder, Some(owner), saved.access)
    }

    fn register(
        &self,
        root: PathBuf,
        folder: Folder,
        owner: Option<String>,
        access: ProjectAccess,
    ) -> AppResult<ProjectInfo> {
        let state = State {
            owner,
            access,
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
    pub(crate) fn current(&self, owner: &str) -> Option<ProjectInfo> {
        self.0.lock().unwrap().values().find_map(|project| {
            let state = project.state.lock().unwrap();
            (state.owner.as_deref() == Some(owner)).then(|| project.info(&state))
        })
    }

    pub(crate) fn owner(&self, id: &str) -> Option<String> {
        self.find(id).ok()?.state.lock().unwrap().owner.clone()
    }

    pub(crate) fn bookmark(&self, id: &str, access: Option<ProjectAccess>) -> AppResult<String> {
        let project = self.find(id)?;
        let bookmark = Bookmark {
            root: project.root.as_path(),
            identity: project.folder.identity,
            access: access.unwrap_or_else(|| project.state.lock().unwrap().access),
        };
        serde_json::to_string(&bookmark).map_err(|e| AppError::Invalid(e.to_string()))
    }

    pub(crate) fn promote(&self, id: &str, owner: &str) -> AppResult<()> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.owner.is_some() || state.revoked {
            return Err(disconnected());
        }
        state.owner = Some(owner.to_owned());
        state.provisional = true;
        Ok(())
    }

    // A rejected first submission deletes the temporary conversation. Preserve
    // the draft's native selection only if no turn has yet used the capability.
    pub(crate) fn deleted(&self, owner: &str) {
        self.remove_owner(owner, true);
    }

    pub(crate) fn forget(&self, owner: &str) {
        self.remove_owner(owner, false);
    }

    fn remove_owner(&self, owner: &str, restore_draft: bool) {
        self.0.lock().unwrap().retain(|_, project| {
            let mut state = project.state.lock().unwrap();
            if state.owner.as_deref() != Some(owner) {
                return true;
            }
            if restore_draft && state.provisional {
                state.provisional = false;
                state.owner = None;
                return true;
            }
            state.revoked = true;
            state.pending.clear();
            false
        });
    }

    pub(crate) fn access(&self, id: &str, access: ProjectAccess) -> AppResult<ProjectInfo> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked {
            return Err(disconnected());
        }
        if state.access != access {
            state.epoch += 1;
            state.access = access;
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
    pub(crate) fn grant(&self, id: &str, owner: &str, cancel: CancelFlag) -> AppResult<Grant> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked || state.owner.as_deref() != Some(owner) {
            return Err(disconnected());
        }
        state.provisional = false;
        let epoch = state.epoch;
        let access = state.access;
        drop(state);
        Ok(Grant {
            project,
            cancel,
            epoch,
            access,
            closed: CancelFlag::default(),
            reads: Default::default(),
            applied: AppliedEdits::default(),
        })
    }
    pub(crate) fn resolve(
        &self,
        id: &str,
        revision: &str,
        apply: bool,
    ) -> AppResult<Option<(String, crate::db::models::MessagePart)>> {
        let project = self.find(id)?;
        let mut state = project.state.lock().unwrap();
        if state.revoked || !state.access.writable || state.access.auto_apply {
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
        let result = if apply {
            project
                .apply(
                    &state,
                    pending.change,
                    pending.edit,
                    &pending.reads,
                    &pending.applied,
                )
                .map(Some)
        } else {
            Ok(None)
        };
        drop(state);
        // Report the specific cause to the waiting tool as well as the UI.
        let outcome = match &result {
            Ok(Some(_))=>Ok(ReviewOutcome::Applied),
            Ok(None)=>Ok(ReviewOutcome::Declined),
            Err(AppError::Invalid(reason)) => Err(invalid(reason)),
            Err(AppError::NotFound(_)) => Err(invalid("File or parent folder no longer exists. Check the path with project_list.")),
            Err(_) => Err(invalid("Could not save the approved change. Check file permissions and available disk space, then use project_read to verify the file.")),
        };
        let _ = pending.sender.send(outcome);
        result
    }
}

/// A cloneable per-turn view. An earlier turn's read cannot authorize an overwrite.
#[derive(Clone)]
pub(crate) struct Grant {
    project: Arc<Project>,
    cancel: CancelFlag,
    epoch: u64,
    access: ProjectAccess,
    closed: CancelFlag,
    reads: Arc<Mutex<Snapshots>>,
    pub(super) applied: AppliedEdits,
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
        self.access.writable
    }
    pub(super) fn auto_apply(&self) -> bool {
        self.access.writable && self.access.auto_apply
    }
    pub(super) async fn apply_automatically(
        &self,
        db: toasty::Db,
        change: ProjectChange,
        edit: Option<serde_json::Value>,
    ) -> AppResult<ReviewOutcome> {
        let grant = self.clone();
        // Once a write starts its receipt must finish even if Rig drops this future.
        tokio::spawn(async move {
            commit_change(&db, move || {
                let state = grant.state()?;
                if !grant.auto_apply() {
                    return Err(invalid("Automatic edits are not enabled for this folder."));
                }
                grant
                    .project
                    .apply(&state, change, edit, &grant.reads, &grant.applied)
                    .map(Some)
            })
            .await
        })
        .await
        .map_err(|e| AppError::Io(e.to_string()))??;
        Ok(ReviewOutcome::Applied)
    }

    pub(crate) fn review_scope(&self) -> ReviewScope {
        ReviewScope(self.clone())
    }

    pub(crate) async fn review(
        &self,
        change: ProjectChange,
        edit: Option<serde_json::Value>,
        send: impl FnOnce(ProjectChange) -> AppResult<()>,
    ) -> AppResult<ReviewOutcome> {
        let (sender, receiver) = oneshot::channel();
        {
            let mut state = self.state()?;
            if !state.access.writable || state.access.auto_apply {
                return Err(invalid("This folder is not in review mode."));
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
                    edit,
                    applied: self.applied.clone(),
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
                receiver.await.unwrap_or(Ok(ReviewOutcome::Conflict))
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
    pub(super) fn walk(
        &self,
        dir: &str,
        visit: impl FnMut(&str, &cap_std::fs::Dir, &str) -> AppResult<bool>,
    ) -> AppResult<bool> {
        let check = || self.state().map(drop);
        check()?;
        let limited = self.project.folder.walk(dir, check, visit)?;
        check()?;
        Ok(limited)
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
        if self.writable() {
            self.reads.lock().unwrap().insert(path, body.clone());
        }
        Ok(body)
    }
    pub(crate) fn propose(&self, path: &str, content: String) -> AppResult<ProjectChange> {
        self.prepare(path, |_| Ok(content))
    }
    pub(super) fn edit(
        &self,
        path: &str,
        edits: &[Replacement],
    ) -> AppResult<(ProjectChange, serde_json::Value)> {
        if edits.is_empty() {
            return Err(invalid("Supply at least one replacement in edits."));
        }
        let mut span = 0..0;
        let change = self.prepare(path, |base| {
            let text = base.ok_or_else(|| invalid("The file does not exist. Check the relative path with project_list or use project_write to create it."))?;
            // Resolve every match on one snapshot. An earlier replacement must
            // never introduce or remove a later match.
            let mut matches = Vec::with_capacity(edits.len());
            for (index, Replacement { old, new }) in edits.iter().enumerate() {
                let problem = |reason: &str| AppError::Invalid(format!("Edit {}: {reason}", index + 1));
                if old.is_empty() {
                    return Err(problem("The old text is empty. Supply a non-empty passage from project_read."));
                }
                let Some(start) = text.find(old) else {
                    return Err(problem("The old text was not found. Use project_read or project_search and copy the exact original text, including indentation, case and line endings."));
                };
                if text.rfind(old) != Some(start) {
                    return Err(problem("The old text matches more than once. Include enough surrounding text to identify a single occurrence."));
                }
                matches.push((start, start + old.len(), new, index + 1));
            }
            matches.sort_unstable_by_key(|m| m.0);
            for pair in matches.windows(2) {
                if pair[0].1 > pair[1].0 {
                    return Err(AppError::Invalid(format!("Edits {} and {} overlap. Combine them into one replacement against the original text.", pair[0].3, pair[1].3)));
                }
            }
            span = matches[0].0..matches.last().unwrap().1;
            let mut changed = String::with_capacity(text.len());
            let mut cursor = 0;
            for (start, end, new, _) in matches {
                changed.push_str(&text[cursor..start]);
                changed.push_str(new);
                cursor = end;
            }
            changed.push_str(&text[cursor..]);
            Ok(changed)
        })?;
        let context = edit_context(
            change.before.as_deref().unwrap(),
            &change.after,
            span.start,
            span.len(),
        );
        Ok((change, context))
    }
    // Blocking work only constructs a value. If the stream dies while this runs,
    // the worker cannot publish an orphaned proposal.
    fn prepare(
        &self,
        path: &str,
        build: impl FnOnce(Option<&str>) -> AppResult<String>,
    ) -> AppResult<ProjectChange> {
        drop(self.state()?);
        if !self.writable() {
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

// A full replacement has no selected range. Trim identical complete lines
// without allocating a line table or splitting a UTF-8 character / CRLF pair.
pub(super) fn write_context(before: &str, after: &str) -> serde_json::Value {
    let at: usize = before
        .split_inclusive('\n')
        .zip(after.split_inclusive('\n'))
        .take_while(|(a, b)| a == b)
        .map(|(line, _)| line.len())
        .sum();
    let same: usize = before[at..]
        .split_inclusive('\n')
        .rev()
        .zip(after[at..].split_inclusive('\n').rev())
        .take_while(|(a, b)| a == b)
        .map(|(line, _)| line.len())
        .sum();
    edit_context(before, after, at, before.len() - at - same)
}

// Anchor the window at the validated match, not a diff that can slide across
// repeated lines. Both sides share the unchanged prefix and suffix, even when
// a replacement splits or joins lines. Keep the original terminators intact.
fn edit_context(before: &str, after: &str, at: usize, old_len: usize) -> serde_json::Value {
    const SURROUNDING: usize = 3;
    let prefix = &before[..at];
    let start = prefix
        .rmatch_indices('\n')
        .nth(SURROUNDING)
        .map_or(0, |(i, _)| i + 1);
    let start_line = 1 + before[..start].bytes().filter(|&b| b == b'\n').count();
    let end = at + old_len;
    let suffix = &before[end..];
    let new_end = after.len() - suffix.len();
    let complete = (end == 0 || before[..end].ends_with('\n'))
        && (new_end == 0 || after[..new_end].ends_with('\n'));
    let keep = suffix
        .match_indices('\n')
        .nth(SURROUNDING - usize::from(complete))
        .map_or(suffix.len(), |(i, _)| i + 1);
    serde_json::json!({
        "startLine": start_line,
        "before": &before[start..end + keep],
        "after": &after[start..new_end + keep],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn writable() -> (tempfile::TempDir, Projects, Grant) {
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let id = projects.attach(dir.path().to_owned(), "new:d").unwrap().id;
        projects.promote(&id, "chat").unwrap();
        let reader = projects.grant(&id, "chat", CancelFlag::default()).unwrap();
        assert!(reader.propose("new.md", "abc".into()).is_err());
        assert!(projects.grant(&id, "other", CancelFlag::default()).is_err());
        let info = projects
            .access(
                &id,
                ProjectAccess {
                    writable: true,
                    auto_apply: false,
                },
            )
            .unwrap();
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
                .review(change, None, |preview| {
                    sent.send(preview).map_err(|_| AppError::ChannelClosed)
                })
                .await
        });
        received.await.unwrap();
        assert!(!task.is_finished());
        task
    }

    fn replace(old: &str, new: &str) -> Replacement {
        Replacement {
            old: old.into(),
            new: new.into(),
        }
    }

    #[test]
    fn more_than_32_reads_evicts_old_edit_authority_until_reread() {
        let (dir, _, grant) = writable();
        for i in 0..=MAX_SNAPSHOTS {
            let name = format!("part{i}.rs");
            fs::write(dir.path().join(&name), "old").unwrap();
            assert_eq!(grant.read(&name).unwrap(), "old");
        }
        assert!(grant.propose("part0.rs", "new".into()).is_err());
        grant.read("part0.rs").unwrap();
        assert_eq!(
            grant
                .propose("part0.rs", "new".into())
                .unwrap()
                .before
                .as_deref(),
            Some("old")
        );
    }
    #[test]
    fn inline_edit_preserves_repeated_neighbors_and_crlf() {
        let (dir, _, grant) = writable();
        let side = "same\r\n".repeat(4);
        let source = format!("{side}let é = 42;\r\n{side}");
        fs::write(dir.path().join("a"), source).unwrap();
        grant.read("a").unwrap();
        let (_, context) = grant.edit("a", &[replace("42", "f(\r\n  1)")]).unwrap();
        let kept = "same\r\n".repeat(3);
        assert_eq!(context["startLine"], 2);
        assert_eq!(context["before"], format!("{kept}let é = 42;\r\n{kept}"));
        assert_eq!(
            context["after"],
            format!("{kept}let é = f(\r\n  1);\r\n{kept}")
        );
    }

    #[test]
    fn complete_line_deletion_and_unterminated_eof_use_exact_boundaries() {
        let context = edit_context("one\na\nb\nc\nd", "a\nb\nc\nd", 0, 4);
        assert_eq!(context["before"], "one\na\nb\nc\n");
        assert_eq!(context["after"], "a\nb\nc\n");
        let context = edit_context("0\n1\n2\n3\n4", "0\n1\n2\n3\n5\n", 8, 1);
        assert_eq!(context["startLine"], 2);
        assert_eq!(context["before"], "1\n2\n3\n4");
        assert_eq!(context["after"], "1\n2\n3\n5\n");
    }

    #[tokio::test]
    async fn approval_is_bound_to_exact_revision_and_original_bytes() {
        let (dir, projects, grant) = writable();
        let id = &grant.project.id;
        let file = dir.path().join("story.md");
        fs::write(&file, "one one two").unwrap();
        assert!(grant.propose("story.md", "blind overwrite".into()).is_err());
        assert_eq!(grant.read("story.md").unwrap(), "one one two");
        assert!(grant.edit("story.md", &[replace("one", "3")]).is_err());
        std::fs::write(dir.path().join("overlap.md"), "aaa").unwrap();
        grant.read("overlap.md").unwrap();
        assert!(grant.edit("overlap.md", &[replace("aa", "b")]).is_err());
        let (first, _) = grant.edit("story.md", &[replace("two", "three")]).unwrap();
        let stale = first.revision.clone();
        let task = start(&grant, first).await;
        let (second, _) = grant.edit("story.md", &[replace("two", "four")]).unwrap();
        assert!(grant
            .review(second, None, |_| panic!("duplicate preview"))
            .await
            .is_err());
        projects.resolve(id, &stale, false).unwrap();
        assert_eq!(task.await.unwrap().unwrap(), ReviewOutcome::Declined);
        assert_eq!(fs::read_to_string(&file).unwrap(), "one one two");

        let (second, _) = grant.edit("story.md", &[replace("two", "four")]).unwrap();
        let revision = second.revision.clone();
        let task = start(&grant, second).await;
        assert!(projects.resolve(id, &stale, true).is_err());
        fs::write(&file, "user edit").unwrap();
        assert!(projects.resolve(id, &revision, true).is_err());
        let reason = task.await.unwrap().unwrap_err().to_string();
        assert!(reason.contains("changed on disk") && reason.contains("project_read"));
        assert!(projects.resolve(id, &revision, false).is_err());
        assert_eq!(grant.read("story.md").unwrap(), "user edit");
        let (third, _) = grant
            .edit("story.md", &[replace("edit", "revision")])
            .unwrap();
        let outcome = grant
            .review(third, None, |change| {
                assert_eq!(change.before.as_deref(), Some("user edit"));
                projects.resolve(id, &change.revision, true).map(|_| ())
            })
            .await
            .unwrap();
        assert_eq!(outcome, ReviewOutcome::Applied);
        assert_eq!(fs::read_to_string(&file).unwrap(), "user revision");
    }

    #[tokio::test]
    async fn entire_batch_is_declined_or_rejected_on_external_changes() {
        let (dir, projects, grant) = writable();
        let file = dir.path().join("page.html");
        fs::write(&file, "titlebody").unwrap();
        grant.read("page.html").unwrap();
        for apply in [false, true] {
            let (change, _) = grant
                .edit(
                    "page.html",
                    &[replace("title", "Title"), replace("body", "Body")],
                )
                .unwrap();
            assert_eq!(change.after, "TitleBody");
            let revision = change.revision.clone();
            let task = start(&grant, change).await;
            if apply {
                fs::write(&file, "external").unwrap();
            }
            let decision = projects.resolve(&grant.project.id, &revision, apply);
            let result = task.await.unwrap();
            if apply {
                assert!(decision.is_err());
                assert!(result.is_err());
                assert_eq!(fs::read_to_string(&file).unwrap(), "external");
            } else {
                decision.unwrap();
                assert_eq!(result.unwrap(), ReviewOutcome::Declined);
                assert_eq!(fs::read_to_string(&file).unwrap(), "titlebody");
            }
        }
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
                    projects.access(id, ProjectAccess::default()).unwrap();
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
        let result = grant
            .review(second, None, |_| Err(AppError::ChannelClosed))
            .await;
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
