//! The same component-by-component policy applies to discovery and known paths.

use super::{
    allowed_name, denied, io_error, open_child_dir, read_at, regular_file, visible_dir, AppError,
    AppResult, Dir, Folder, MAX_BYTES, MAX_ENTRIES, MAX_PATH_BYTES, MAX_SCANNED,
};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::io;

// Count raw directory entries, including skipped names, across the entire walk.
const MAX_WALK_ENTRIES: usize = 16_384;
const MAX_DEPTH: usize = 64;
const MAX_IGNORE_BYTES: usize = 4 * MAX_BYTES;

#[derive(Default)]
struct Rules {
    matchers: Vec<Gitignore>,
    bytes: usize,
}

impl Rules {
    // False means the scan exhausted its aggregate policy budget. The
    // caller must stop before inspecting any entries in this directory.
    fn load(
        &mut self,
        dir: &Dir,
        path: &str,
        check: &mut impl FnMut() -> AppResult<()>,
    ) -> AppResult<bool> {
        // Only absence means no rules. Never fall back to ambient paths or
        // silently expose a subtree when its policy cannot be read or parsed.
        let text = match read_at(dir, ".gitignore") {
            Ok((text, _)) => text,
            Err(AppError::NotFound(_)) => return Ok(true),
            Err(err) => return Err(err),
        };
        self.bytes += text.len();
        if self.bytes > MAX_IGNORE_BYTES {
            return Ok(false);
        }
        let invalid = |_| AppError::Invalid("Invalid project ignore rules.".into());
        let mut builder = GitignoreBuilder::new(path);
        // A different spelling of a known path must not bypass the rules on
        // platforms where file names are normally case-insensitive.
        builder
            .case_insensitive(cfg!(any(windows, target_os = "macos")))
            .map_err(invalid)?;
        for line in text.trim_start_matches('\u{feff}').lines() {
            check()?;
            builder.add_line(None, line).map_err(invalid)?;
        }
        let matcher = builder.build().map_err(invalid)?;
        if !matcher.is_empty() {
            self.matchers.push(matcher);
        }
        Ok(true)
    }

    fn ignored(&self, path: &str, is_dir: bool) -> bool {
        for matcher in self.matchers.iter().rev() {
            let result = matcher.matched(path, is_dir);
            if !result.is_none() {
                return result.is_ignore();
            }
        }
        false
    }

    // Include the trailing slash in the sort key so depth-first traversal
    // visits a.txt, a/b, a0 in full relative path order.
    fn entries(
        &self,
        dir: &Dir,
        path: &str,
        remaining: &mut usize,
        check: &mut impl FnMut() -> AppResult<()>,
    ) -> AppResult<(Vec<String>, bool)> {
        let mut paths = Vec::new();
        let mut limited = false;
        for entry in dir.entries().map_err(io_error)? {
            check()?;
            let entry = entry.map_err(io_error)?;
            if *remaining == 0 {
                limited = true;
                break;
            }
            *remaining -= 1;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|s| allowed_name(s)) else {
                continue;
            };
            let meta = match dir.symlink_metadata(name) {
                Ok(meta) => meta,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(io_error(e)),
            };
            let is_dir = visible_dir(&meta);
            if !is_dir && !regular_file(&meta) {
                continue;
            }
            let mut child = if path.is_empty() {
                name.to_owned()
            } else {
                format!("{path}/{name}")
            };
            if child.len() > MAX_PATH_BYTES || self.ignored(&child, is_dir) {
                continue;
            }
            if is_dir {
                child.push('/');
            }
            paths.push(child);
        }
        paths.sort_unstable();
        Ok((paths, limited))
    }
}

fn directory_input(path: &str) -> AppResult<&str> {
    if path.starts_with('/') {
        return Err(denied());
    }
    Ok(path.strip_suffix('/').unwrap_or(path))
}

impl Folder {
    fn directory(&self, path: &str) -> AppResult<(Dir, Rules)> {
        self.resolve(path, &mut || Ok(()))?
            .ok_or_else(|| AppError::Invalid("Project ignore rules are too large.".into()))
    }

    fn resolve(
        &self,
        path: &str,
        check: &mut impl FnMut() -> AppResult<()>,
    ) -> AppResult<Option<(Dir, Rules)>> {
        check()?;
        if path.len() > MAX_PATH_BYTES || (!path.is_empty() && !path.split('/').all(allowed_name)) {
            return Err(denied());
        }
        let mut rules = Rules::default();
        let mut dir = self.root.try_clone().map_err(io_error)?;
        let mut prefix = "";
        let mut parts = path.split_terminator('/');
        loop {
            if !rules.load(&dir, prefix, check)? {
                return Ok(None);
            }
            let Some(part) = parts.next() else {
                return Ok(Some((dir, rules)));
            };
            // NOFOLLOW applies only to the final component. Check each prefix
            // before opening it: a negation cannot resurrect an excluded parent.
            check()?;
            let start = prefix.len() + usize::from(!prefix.is_empty());
            prefix = &path[..start + part.len()];
            if rules.ignored(prefix, true) {
                return Err(denied());
            }
            dir = open_child_dir(&dir, part)?;
        }
    }

    pub(super) fn file_parent<'a>(&self, path: &'a str) -> AppResult<(Dir, &'a str)> {
        if path.len() > MAX_PATH_BYTES || path.starts_with('/') {
            return Err(denied());
        }
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        if !allowed_name(name) {
            return Err(denied());
        }
        let (dir, rules) = self.directory(parent)?;
        if rules.ignored(path, false) {
            return Err(denied());
        }
        Ok((dir, name))
    }

    pub(crate) fn list(&self, directory: &str) -> AppResult<Vec<String>> {
        let path = directory_input(directory)?;
        let (dir, rules) = self.directory(path)?;
        let mut remaining = MAX_SCANNED;
        let (mut paths, _) = rules.entries(&dir, path, &mut remaining, &mut || Ok(()))?;
        paths.truncate(MAX_ENTRIES);
        Ok(paths)
    }

    /// Visit eligible files in project-relative path order. Only a hard scan
    /// limit returns true; a visitor requesting an early stop returns false.
    pub(crate) fn walk(
        &self,
        dir: &str,
        mut check: impl FnMut() -> AppResult<()>,
        mut visit: impl FnMut(&str, &Dir, &str) -> AppResult<bool>,
    ) -> AppResult<bool> {
        let path = directory_input(dir)?;
        let Some((root, mut rules)) = self.resolve(path, &mut check)? else {
            return Ok(true);
        };
        let mut remaining = MAX_WALK_ENTRIES;
        let (paths, limited) = rules.entries(&root, path, &mut remaining, &mut check)?;
        if limited {
            // A partial directory would depend on OS enumeration order.
            return Ok(true);
        }
        // Keep only the active branch pinned, restoring the parent's rules
        // when a directory is exhausted. No path is reopened from the root.
        let mut stack = vec![(root, paths.into_iter(), 0)];
        while !stack.is_empty() {
            check()?;
            let depth = stack.len();
            let (parent, entries, inherited) = stack.last_mut().unwrap();
            let Some(entry) = entries.next() else {
                rules.matchers.truncate(*inherited);
                stack.pop();
                continue;
            };
            let path = entry.trim_end_matches('/');
            let name = path.rsplit('/').next().unwrap();
            if !entry.ends_with('/') {
                if !visit(path, parent, name)? {
                    return Ok(false);
                }
                continue;
            }
            if depth >= MAX_DEPTH {
                return Ok(true);
            }
            let child = open_child_dir(parent, name)?;
            let inherited = rules.matchers.len();
            if !rules.load(&child, path, &mut check)? {
                return Ok(true);
            }
            let (paths, limited) = rules.entries(&child, path, &mut remaining, &mut check)?;
            if limited {
                return Ok(true);
            }
            stack.push((child, paths.into_iter(), inherited));
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn policy_budget_stops_before_exposing_an_unchecked_subtree() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = Folder::open(tmp.path()).unwrap();
        let comment = "#".repeat(MAX_BYTES);
        let mut path = tmp.path().to_owned();
        for _ in 0..MAX_IGNORE_BYTES / MAX_BYTES {
            fs::write(path.join(".gitignore"), &comment).unwrap();
            path.push("child");
            fs::create_dir(&path).unwrap();
        }
        fs::write(path.join(".gitignore"), "excluded").unwrap();
        fs::write(path.join("excluded"), "hidden").unwrap();
        let subtree = path
            .strip_prefix(tmp.path())
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for dir in ["", &subtree] {
            assert!(folder
                .walk(dir, || Ok(()), |_, _, _| panic!("unchecked file"))
                .unwrap());
        }
        assert!(folder.list(&subtree).is_err());
        assert!(folder.read(&format!("{subtree}/excluded")).is_err());
    }

    #[test]
    fn depth_limit_reports_incomplete_scan_but_a_focused_walk_can_continue() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = Folder::open(tmp.path()).unwrap();
        let path = "d/".repeat(MAX_DEPTH);
        fs::create_dir_all(tmp.path().join(&path)).unwrap();
        fs::write(tmp.path().join(&path).join("leaf"), "leaf").unwrap();
        assert!(folder
            .walk("", || Ok(()), |_, _, _| panic!("too deep"))
            .unwrap());
        let mut seen = Vec::new();
        assert!(!folder
            .walk(
                "d",
                || Ok(()),
                |path, _, _| {
                    seen.push(path.to_owned());
                    Ok(true)
                }
            )
            .unwrap());
        assert_eq!(seen, [format!("{path}leaf")]);
    }
}
