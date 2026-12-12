//! Git metadata read directly from `.git` (no subprocess).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Lightweight repository state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitMetadata {
    pub is_repository: bool,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub worktree: bool,
}

/// Inspects git metadata for a workspace root.
#[must_use]
pub fn inspect(root: &Path) -> GitMetadata {
    let marker = root.join(".git");
    let (git_dir, worktree) = match resolve_git_dir(&marker) {
        Some(value) => value,
        None => return GitMetadata::default(),
    };

    let head = fs::read_to_string(git_dir.join("HEAD"))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());

    let branch = head.as_deref().and_then(|value| {
        value
            .strip_prefix("ref: refs/heads/")
            .map(std::string::ToString::to_string)
    });

    GitMetadata {
        is_repository: true,
        branch,
        head,
        worktree,
    }
}

fn resolve_git_dir(marker: &Path) -> Option<(PathBuf, bool)> {
    if marker.is_dir() {
        return Some((marker.to_path_buf(), false));
    }
    let contents = fs::read_to_string(marker).ok()?;
    let target = contents.strip_prefix("gitdir:")?.trim();
    let target = if Path::new(target).is_absolute() {
        PathBuf::from(target)
    } else {
        marker.parent()?.join(target)
    };
    target.is_dir().then_some((target, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn reads_branch_from_head() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let metadata = inspect(dir.path());
        assert!(metadata.is_repository);
        assert_eq!(metadata.branch.as_deref(), Some("main"));
        assert!(!metadata.worktree);
    }

    #[test]
    fn detached_head_has_no_branch() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(
            dir.path().join(".git/HEAD"),
            "0123456789abcdef0123456789abcdef01234567\n",
        )
        .unwrap();

        let metadata = inspect(dir.path());
        assert!(metadata.is_repository);
        assert_eq!(metadata.branch, None);
        assert!(metadata.head.is_some());
    }

    #[test]
    fn non_repository_is_reported_honestly() {
        let dir = tempdir().unwrap();
        let metadata = inspect(dir.path());
        assert!(!metadata.is_repository);
        assert_eq!(metadata.branch, None);
    }
}
