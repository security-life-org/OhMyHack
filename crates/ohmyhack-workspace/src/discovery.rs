//! Workspace root discovery.

use crate::error::WorkspaceError;
use std::fs;
use std::path::{Path, PathBuf};

/// Project markers used to identify a repository root when walking upward.
const PROJECT_MARKERS: &[&str] = &[
    ".git",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "composer.json",
    "Gemfile",
    "mix.exs",
];

/// A canonical repository directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRoot {
    path: PathBuf,
}

impl WorkspaceRoot {
    /// Opens an explicit workspace directory.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(WorkspaceError::Missing(path.to_path_buf()));
        }
        if !path.is_dir() {
            return Err(WorkspaceError::NotDirectory(path.to_path_buf()));
        }
        let path = path.canonicalize().map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Self { path })
    }

    /// Discovers the nearest project root at or above `start`.
    ///
    /// If no marker is found, the canonical starting directory is used.
    pub fn discover(start: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let start = start.as_ref();
        if !start.exists() {
            return Err(WorkspaceError::Missing(start.to_path_buf()));
        }
        let mut current = if start.is_file() {
            start.parent().unwrap_or(start).to_path_buf()
        } else {
            start.to_path_buf()
        };
        current = current
            .canonicalize()
            .map_err(|source| WorkspaceError::Io {
                path: current.clone(),
                source,
            })?;

        let original = current.clone();
        loop {
            if PROJECT_MARKERS
                .iter()
                .any(|marker| current.join(marker).exists())
            {
                return Ok(Self { path: current });
            }
            if !current.pop() {
                return Ok(Self { path: original });
            }
        }
    }

    /// Canonical workspace path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Git directory for this workspace, if present.
    #[must_use]
    pub fn git_dir(&self) -> Option<PathBuf> {
        let marker = self.path.join(".git");
        if marker.is_dir() {
            return Some(marker);
        }
        // Worktrees/submodules use a `.git` file with a `gitdir:` pointer.
        let contents = fs::read_to_string(&marker).ok()?;
        let target = contents.strip_prefix("gitdir:")?.trim();
        let target = if Path::new(target).is_absolute() {
            PathBuf::from(target)
        } else {
            self.path.join(target)
        };
        target.is_dir().then_some(target)
    }

    /// Returns whether the workspace is a git repository.
    #[must_use]
    pub fn is_git_repository(&self) -> bool {
        self.git_dir().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn discovers_nearest_project_root() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("nested/deep")).unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\nname=\"x\"").unwrap();

        let root = WorkspaceRoot::discover(dir.path().join("nested/deep")).unwrap();
        assert_eq!(root.path(), dir.path().canonicalize().unwrap());
    }

    #[test]
    fn falls_back_to_start_directory() {
        let dir = tempdir().unwrap();
        let root = WorkspaceRoot::discover(dir.path()).unwrap();
        assert_eq!(root.path(), dir.path().canonicalize().unwrap());
    }

    #[test]
    fn missing_path_is_rejected() {
        let dir = tempdir().unwrap();
        assert!(matches!(
            WorkspaceRoot::open(dir.path().join("missing")),
            Err(WorkspaceError::Missing(_))
        ));
    }

    #[test]
    fn file_path_is_rejected() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "x").unwrap();
        assert!(matches!(
            WorkspaceRoot::open(&file),
            Err(WorkspaceError::NotDirectory(_))
        ));
    }
}
