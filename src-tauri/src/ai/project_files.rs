//! File access for a single native folder selection. Model paths never reach ambient I/O.

mod walk;

use std::io::{self, Read, Write};
use std::sync::Mutex;

use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
#[cfg(unix)]
use cap_std::fs::OpenOptionsExt;
use cap_std::fs::{Dir, Metadata, OpenOptions};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

pub(crate) const MAX_BYTES: usize = 256 * 1024;
const MAX_PATH_BYTES: usize = 1024;
const MAX_ENTRIES: usize = 200;
const MAX_SCANNED: usize = 2048;

// Two chats may independently select the same folder. Serialize the final
// compare-and-rename across grants, not the staging writes or model reads.
static REPLACE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct FolderIdentity {
    device: u64,
    inode: u64,
    // Where available this also detects reuse of an inode after deletion.
    created: Option<std::time::SystemTime>,
}

pub(crate) struct Folder {
    root: Dir,
    pub(super) identity: FolderIdentity,
}

impl Folder {
    pub(crate) fn open(path: impl AsRef<std::path::Path>) -> AppResult<Self> {
        let path = path.as_ref();
        // Only a native selection or a saved selection can supply the ambient path.
        // Pin the directory itself rather than resolving it again for tool calls.
        if !path.is_absolute() {
            return Err(denied());
        }
        let parent = path.parent().ok_or_else(denied)?;
        let name = path.file_name().ok_or_else(denied)?;
        let parent =
            Dir::open_ambient_dir(parent, cap_std::ambient_authority()).map_err(io_error)?;
        let root = open_child_dir(&parent, name)?;
        // cap-fs-ext uses the volume serial and file index on Windows. Take
        // both from the pinned handle, not a second lookup of the pathname.
        let meta = root.dir_metadata().map_err(io_error)?;
        let identity = FolderIdentity {
            device: meta.dev(),
            inode: meta.ino(),
            created: meta.created().ok().map(|time| time.into_std()),
        };
        Ok(Self { root, identity })
    }

    pub(crate) fn read(&self, path: &str) -> AppResult<String> {
        let (dir, name) = self.file_parent(path)?;
        Ok(read_at(&dir, name)?.0)
    }

    pub(crate) fn check_new(&self, path: &str) -> AppResult<()> {
        let (dir, name) = self.file_parent(path)?;
        match dir.symlink_metadata(name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_error(e)),
            Ok(_) => Err(AppError::Invalid("This path already exists but has not been read since the last change in this turn. Call project_read on the same path and wait for its result before editing or replacing it.".into())),
        }
    }

    pub(crate) fn apply(&self, path: &str, before: Option<&str>, after: &str) -> AppResult<()> {
        check_text(after)?;
        let (dir, name) = self.file_parent(path)?;
        // Prepare a complete sibling before publishing it. Never truncate a path
        // that could have acquired a link or changed since the preview.
        let temp = format!(".pippo-{}.tmp", Uuid::new_v4());
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create_new(true)
            .follow(FollowSymlinks::No);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = dir.open_with(&temp, &options).map_err(io_error)?;
        let result = (|| {
            file.write_all(after.as_bytes()).map_err(io_error)?;
            file.sync_all().map_err(io_error)?;
            if let Some(expected) = before {
                let _guard = REPLACE
                    .lock()
                    .map_err(|_| AppError::Io("Project updates are unavailable.".into()))?;
                let (actual, meta) = match read_at(&dir, name) {
                    Err(AppError::NotFound(_)) => return Err(conflict()),
                    result => result?,
                };
                if actual != expected {
                    return Err(conflict());
                }
                if meta.permissions().readonly() {
                    return Err(denied());
                }
                file.set_permissions(meta.permissions()).map_err(io_error)?;
                dir.rename(&temp, &dir, name).map_err(io_error)
            } else {
                // Unlike rename, link cannot overwrite a concurrently created file.
                dir.hard_link(&temp, &dir, name).map_err(io_error)
            }
        })();
        drop(file);
        if before.is_none() || result.is_err() {
            let cleanup = dir.remove_file(&temp).map_err(io_error);
            result?;
            cleanup?;
        }
        Ok(())
    }
}

fn open_child_dir(parent: &Dir, name: impl AsRef<std::path::Path>) -> AppResult<Dir> {
    // Reject junctions and other Windows reparse points before opening them.
    #[cfg(windows)]
    if !visible_dir(&parent.symlink_metadata(&name).map_err(io_error)?) {
        return Err(denied());
    }
    let dir = parent.open_dir_nofollow(name).map_err(io_error)?;
    if !visible_dir(&dir.dir_metadata().map_err(io_error)?) {
        return Err(denied());
    }
    Ok(dir)
}

/// Read one basename in its pinned parent. Only policy loading may use .gitignore.
pub(super) fn read_at(dir: &Dir, name: &str) -> AppResult<(String, Metadata)> {
    if name.contains('/') || (name != ".gitignore" && !allowed_name(name)) {
        return Err(denied());
    }
    if !regular_file(&dir.symlink_metadata(name).map_err(io_error)?) {
        return Err(denied());
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    // A FIFO or terminal substituted between stat and open must not block chat.
    #[cfg(unix)]
    options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    let file = dir.open_with(name, &options).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !regular_file(&meta) {
        return Err(denied());
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(too_large());
    }
    let mut text = String::with_capacity(meta.len() as usize + 1);
    file.take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(io_error)?;
    check_text(&text)?;
    Ok((text, meta))
}

fn check_text(text: &str) -> AppResult<()> {
    if text.len() > MAX_BYTES {
        return Err(too_large());
    }
    if text
        .bytes()
        .any(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t' | 0x0c))
    {
        return Err(not_text());
    }
    Ok(())
}

fn visible_dir(meta: &Metadata) -> bool {
    meta.is_dir() && visible(meta)
}

fn regular_file(meta: &Metadata) -> bool {
    meta.is_file() && visible(meta) && meta.nlink() == 1
}

fn visible(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        // Hidden, system, or any reparse point (including directory junctions).
        if meta.file_attributes() & (0x2 | 0x4 | 0x400) != 0 {
            return false;
        }
    }
    !meta.is_symlink()
}

fn allowed_name(name: &str) -> bool {
    // Use the same portable grammar on every host, including for names in listings.
    if name.is_empty()
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    if ["con", "prn", "aux", "nul", "conin$", "conout$"]
        .iter()
        .any(|n| stem.eq_ignore_ascii_case(n))
        || (stem
            .get(..3)
            .is_some_and(|s| s.eq_ignore_ascii_case("com") || s.eq_ignore_ascii_case("lpt"))
            && matches!(
                &stem[3..],
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            ))
        || stem
            .rsplit_once('~')
            .is_some_and(|(_, n)| n.starts_with(|c: char| c.is_ascii_digit()))
    {
        return false;
    }
    const SKIP: &[&str] = &[
        "node_modules",
        "target",
        "dist",
        "build",
        "out",
        "vendor",
        "venv",
        "__pycache__",
        "coverage",
    ];
    const SENSITIVE: &[&str] = &[
        "id_rsa",
        "id_dsa",
        "id_ecdsa",
        "id_ed25519",
        "id_ecdsa_sk",
        "id_ed25519_sk",
        "authorized_keys",
        "known_hosts",
        "netrc",
        "kubeconfig",
        "shadow",
        "passwd",
    ];
    const PRIVATE: &[&str] = &[
        "secret",
        "secrets",
        "credential",
        "credentials",
        "password",
        "passwords",
        "token",
        "tokens",
        "apikey",
        "privatekey",
        "keychain",
        "keystore",
    ];
    const PRIVATE_EXT: &[&str] = &[
        "env", "pem", "key", "p8", "ppk", "p12", "pfx", "jks", "kdbx", "gpg", "crt", "cer", "der",
    ];
    !SKIP.iter().any(|n| name.eq_ignore_ascii_case(n))
        && !SENSITIVE.iter().any(|n| stem.eq_ignore_ascii_case(n))
        && !name
            .split(['.', '-', '_'])
            .any(|part| PRIVATE.iter().any(|n| part.eq_ignore_ascii_case(n)))
        && !name
            .split('.')
            .any(|part| PRIVATE_EXT.iter().any(|n| part.eq_ignore_ascii_case(n)))
}

fn io_error(error: io::Error) -> AppError {
    match error.kind() {
        io::ErrorKind::AlreadyExists => conflict(),
        io::ErrorKind::NotFound => AppError::NotFound("Project file or folder".into()),
        io::ErrorKind::InvalidData => not_text(),
        kind => AppError::Io(format!("Project file access failed: {kind}")),
    }
}

fn denied() -> AppError {
    AppError::Invalid("This project path is not allowed.".into())
}

fn conflict() -> AppError {
    AppError::Invalid("The file changed on disk since the proposal. Use project_read to check the current contents before proposing a new change.".into())
}

fn too_large() -> AppError {
    AppError::Invalid(format!(
        "Project files must be at most {} KiB.",
        MAX_BYTES / 1024
    ))
}

fn not_text() -> AppError {
    AppError::Invalid("Only UTF-8 text files are supported.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    fn project() -> (TempDir, Folder) {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("project");
        fs::create_dir(&root).unwrap();
        (tmp, Folder::open(root).unwrap())
    }

    #[test]
    fn lists_one_level_with_reusable_paths_and_omits_private_entries() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        for name in ["src", "node_modules", "target", ".git", "build"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        for name in [
            "z.txt",
            "src/hello.rs",
            "a.md",
            "build.rs",
            ".env",
            "private.PEM",
            "credentials.json",
            "id_ed25519",
        ] {
            fs::write(root.join(name), "hello").unwrap();
        }
        assert_eq!(
            folder.list("").unwrap(),
            ["a.md", "build.rs", "src/", "z.txt"]
        );
        assert_eq!(folder.list("src/").unwrap(), ["src/hello.rs"]);
        assert_eq!(folder.read("src/hello.rs").unwrap(), "hello");
        assert!(folder.read("src").is_err());
        assert!(folder.list("target").is_err());
        assert!(folder.read("credentials.json").is_err());
        assert!(folder.apply("private.PEM", Some("hello"), "other").is_err());
        assert_eq!(
            fs::read_to_string(root.join("private.PEM")).unwrap(),
            "hello"
        );
    }

    fn walked(folder: &Folder, dir: &str) -> AppResult<Vec<String>> {
        let mut files = Vec::new();
        let limited = folder.walk(
            dir,
            || Ok(()),
            |path, parent, name| {
                assert_eq!(read_at(parent, name)?.0, folder.read(path)?);
                files.push(path.to_owned());
                Ok(true)
            },
        )?;
        assert!(!limited);
        Ok(files)
    }

    #[test]
    fn nested_rules_apply_to_known_paths_subtrees_and_proposals() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        fs::create_dir_all(root.join("src/deep")).unwrap();
        fs::create_dir_all(root.join("src/cache")).unwrap();
        fs::create_dir(root.join("tests")).unwrap();
        fs::write(root.join("tests/keep.log"), "excluded in this sibling").unwrap();
        fs::write(
            root.join(".gitignore"),
            "\u{feff}*.log\r\n/cache/\nsrc/cache/\n!src/cache/keep\n/src/deep/root\n",
        )
        .unwrap();
        fs::write(
            root.join("src/.gitignore"),
            "!keep.log\n/local\n/deep/local-only\n",
        )
        .unwrap();
        fs::write(root.join("src/deep/.gitignore"), "keep.log\n!ok.log\n").unwrap();
        for path in [
            "keep.log",
            "src/keep.log",
            "src/local",
            "src/cache/keep",
            "src/deep/root",
            "src/deep/local",
            "src/deep/local-only",
            "src/deep/keep.log",
            "src/deep/ok.log",
            "src/deep/drop.log",
        ] {
            fs::write(root.join(path), path).unwrap();
        }
        let expected = ["src/deep/local", "src/deep/ok.log", "src/keep.log"];
        assert_eq!(walked(&folder, "").unwrap(), expected);
        assert_eq!(walked(&folder, "src/").unwrap(), expected);
        assert_eq!(walked(&folder, "src/deep").unwrap(), expected[..2]);
        assert_eq!(folder.list("").unwrap(), ["src/", "tests/"]);
        assert_eq!(folder.list("src").unwrap(), ["src/deep/", "src/keep.log"]);
        assert_eq!(folder.list("src/deep").unwrap(), expected[..2]);
        for path in ["src/cache", "src/cache/", "src//", "/", "../project"] {
            assert!(folder.list(path).is_err(), "{path}");
            assert!(walked(&folder, path).is_err(), "{path}");
        }
        for path in [
            ".gitignore",
            "keep.log",
            "src/local",
            "src/cache/keep",
            "src/deep/root",
            "src/deep/local-only",
            "src/deep/keep.log",
            "src/deep/drop.log",
            "src//keep.log",
        ] {
            assert!(folder.read(path).is_err(), "{path}");
        }
        assert!(folder.check_new("src/new.log").is_err());
        assert!(folder.apply("src/new.log", None, "new").is_err());
        assert!(folder
            .apply("src/local", Some("src/local"), "changed")
            .is_err());
        assert_eq!(
            fs::read_to_string(root.join("src/local")).unwrap(),
            "src/local"
        );
    }

    #[test]
    fn walks_in_path_order_and_never_unignores_private_or_generated_files() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        fs::write(root.join(".gitignore"), "*\n!*\n").unwrap();
        for dir in ["a", ".internal", "dist", "node_modules", "credentials"] {
            fs::create_dir(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("z"), dir).unwrap();
        }
        for path in [
            "z",
            "a/b",
            "a.txt",
            "a0",
            "a/private.pem",
            "a/.hidden",
            "a/access-token.json",
        ] {
            fs::write(root.join(path), path).unwrap();
        }
        assert_eq!(
            walked(&folder, "").unwrap(),
            ["a.txt", "a/b", "a/z", "a0", "z"]
        );
        for dir in [".internal", "dist", "node_modules", "credentials"] {
            assert!(walked(&folder, dir).is_err());
        }
    }

    #[test]
    fn walk_stops_across_levels_and_propagates_both_callback_errors() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        fs::create_dir(root.join("a")).unwrap();
        for path in ["a/first", "a/second", "last"] {
            fs::write(root.join(path), path).unwrap();
        }
        let mut seen = Vec::new();
        assert!(!folder
            .walk(
                "",
                || Ok(()),
                |path, _, _| {
                    seen.push(path.to_owned());
                    Ok(false)
                }
            )
            .unwrap());
        assert_eq!(seen, ["a/first"]);
        let cancelled = std::cell::Cell::new(false);
        let result = folder.walk(
            "",
            || {
                if cancelled.get() {
                    Err(AppError::ChannelClosed)
                } else {
                    Ok(())
                }
            },
            |_, _, _| {
                assert!(!cancelled.replace(true));
                Ok(true)
            },
        );
        assert!(matches!(result, Err(AppError::ChannelClosed)));
        let result = folder.walk("", || Ok(()), |_, _, _| Err(AppError::Io("visitor".into())));
        assert!(matches!(result, Err(AppError::Io(message)) if message == "visitor"));
    }

    #[cfg(unix)]
    #[test]
    fn linked_ignore_file_is_never_loaded_or_silently_bypassed() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        fs::write(tmp.path().join("outside"), "unrelated").unwrap();
        fs::write(root.join("file"), "inside").unwrap();
        std::os::unix::fs::symlink("../outside", root.join(".gitignore")).unwrap();
        assert!(folder.list("").is_err());
        assert!(folder.read("file").is_err());
        assert!(walked(&folder, "").is_err());
    }

    #[test]
    fn rejects_unsafe_paths_for_reads_creates_and_replacements() {
        let (tmp, folder) = project();
        fs::write(tmp.path().join("outside"), "original").unwrap();
        for path in [
            "",
            ".",
            "..",
            "../outside",
            "./file",
            "/absolute",
            "a//b",
            "a/../b",
            "a/./b",
            "a/",
            "a/.git/config",
            "D:relative",
            "C:/file",
            "\\\\server\\share",
            "a\\b",
            "doc:stream",
            "CON.txt",
            "LPT1",
            "NUL ",
            "file.",
            "name\nother",
            "name\0",
            "x.env.local",
            "new.KEY",
        ] {
            assert!(folder.read(path).is_err(), "{path}");
            assert!(folder.check_new(path).is_err(), "{path}");
            assert!(folder.apply(path, None, "new").is_err(), "{path}");
            assert!(
                folder.apply(path, Some("original"), "new").is_err(),
                "{path}"
            );
        }
        assert_eq!(
            fs::read_to_string(tmp.path().join("outside")).unwrap(),
            "original"
        );
        assert!(folder.list("..").is_err());
        assert!(folder.list("/").is_err());
        assert!(folder.list("").unwrap().is_empty());
        let err = folder.read("missing").unwrap_err().to_string();
        assert!(!err.contains(tmp.path().to_str().unwrap()));
    }

    #[test]
    fn large_directory_returns_a_bounded_sorted_subset() {
        let (tmp, folder) = project();
        for n in 0..=MAX_ENTRIES {
            fs::write(tmp.path().join(format!("project/file{n}")), "").unwrap();
        }
        let entries = folder.list("").unwrap();
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert!(entries.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn only_applies_the_reviewed_version_to_an_existing_parent() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        assert!(folder.check_new("missing/note").is_err());
        assert!(folder.apply("missing/note", None, "new").is_err());
        assert!(folder.apply("note", Some(""), "new").is_err());
        folder.check_new("note").unwrap();
        assert!(!root.join("note").exists());
        folder.apply("note", None, "original").unwrap();
        assert!(folder.check_new("note").is_err());
        assert!(folder.apply("note", None, "duplicate").is_err());
        assert_eq!(folder.read("note").unwrap(), "original");
        fs::write(root.join("note"), "external").unwrap();
        assert!(folder.apply("note", Some("original"), "stale").is_err());
        assert_eq!(folder.read("note").unwrap(), "external");
        folder
            .apply("note", Some("external"), "approved\r\n")
            .unwrap();
        assert_eq!(folder.read("note").unwrap(), "approved\r\n");
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[test]
    fn separate_grants_cannot_both_replace_the_same_original() {
        let (tmp, first) = project();
        let second = Folder::open(tmp.path().join("project")).unwrap();
        first.apply("note", None, "original").unwrap();
        let start = std::sync::Barrier::new(2);
        let update = |folder: &Folder, value: &str| {
            start.wait();
            folder.apply("note", Some("original"), value)
        };
        std::thread::scope(|s| {
            let a = s.spawn(|| update(&first, "first"));
            let b = update(&second, "second");
            let a = a.join().unwrap();
            assert_ne!(a.is_ok(), b.is_ok());
            assert_eq!(
                first.read("note").unwrap(),
                if a.is_ok() { "first" } else { "second" }
            );
        });
    }

    #[test]
    fn bounds_text_in_bytes_in_both_directions() {
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        let mut text = "é".repeat(MAX_BYTES / 2);
        folder.apply("edge", None, &text).unwrap();
        assert_eq!(folder.read("edge").unwrap(), text);
        text.push('x');
        for bad in [text.as_str(), "a\0b", "\x01\x02"] {
            fs::write(root.join("bad"), bad).unwrap();
            assert!(folder.read("bad").is_err());
            assert!(folder.apply("new", None, bad).is_err());
        }
        fs::write(root.join("bad"), [0xff, 0xfe]).unwrap();
        assert!(folder.read("bad").is_err());
        assert!(!root.join("new").exists());
    }

    #[cfg(unix)]
    #[test]
    fn blocks_links_special_files_and_root_redirection() {
        use std::os::unix::{fs::symlink, net::UnixListener};
        let (tmp, folder) = project();
        let root = tmp.path().join("project");
        let outside = tmp.path().join("outside");
        fs::write(&outside, "outside").unwrap();
        fs::write(root.join("plain"), "inside").unwrap();
        fs::hard_link(&outside, root.join("hard")).unwrap();
        symlink(&outside, root.join("link")).unwrap();
        symlink("plain", root.join("internal")).unwrap();
        symlink("missing", root.join("dangling")).unwrap();
        symlink("..", root.join("parent")).unwrap();
        let _socket = UnixListener::bind(root.join("socket")).unwrap();
        assert_eq!(folder.list("").unwrap(), ["plain"]);
        assert_eq!(walked(&folder, "").unwrap(), ["plain"]);
        assert!(walked(&folder, "parent").is_err());
        assert!(folder.list("parent").is_err());
        for path in [
            "link",
            "internal",
            "dangling",
            "hard",
            "socket",
            "parent/outside",
        ] {
            assert!(folder.read(path).is_err());
            assert!(folder.check_new(path).is_err());
            assert!(folder.apply(path, None, "new").is_err());
            assert!(folder.apply(path, Some("outside"), "new").is_err());
        }
        assert!(folder.apply("parent/new", None, "new").is_err());
        assert!(!tmp.path().join("new").exists());
        assert_eq!(fs::read_to_string(&outside).unwrap(), "outside");
        fs::rename(&root, tmp.path().join("moved")).unwrap();
        symlink(tmp.path(), &root).unwrap();
        assert!(Folder::open(root).is_err());
        assert_eq!(folder.read("plain").unwrap(), "inside");
        fs::write(tmp.path().join("moved/.gitignore"), "plain\n").unwrap();
        assert!(walked(&folder, "").unwrap().is_empty());
        assert!(folder.read("plain").is_err());
        assert!(folder.read("outside").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn replacement_retains_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, folder) = project();
        let file = tmp.path().join("project/script");
        fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
        folder.apply("script", Some("old"), "new").unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }
}
