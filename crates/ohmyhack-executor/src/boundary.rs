//! Canonical workspace containment and symlink-aware path resolution.
//!
//! A simple prefix string check is not sufficient for authorization. This
//! module canonicalizes the workspace root once and rejects:
//!
//! - absolute paths supplied to relative-path APIs,
//! - `..` traversal,
//! - symlinks anywhere in the accessed path,
//! - resolved paths that leave the workspace.
//!
//! Rejecting symlinks is intentionally strict. It removes a large
//! time-of-check/time-of-use attack surface at the cost of not following
//! in-repo symlinked files. Read-only symlink support can be added later behind
//! an explicit policy.

use crate::error::PathError;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// A workspace root that all filesystem access is confined to.
#[derive(Debug, Clone)]
pub struct WorkspaceBoundary {
    root: PathBuf,
}

impl WorkspaceBoundary {
    /// Canonicalizes and validates a workspace directory.
    pub fn new(path: impl AsRef<Path>) -> Result<Self, PathError> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(PathError::WorkspaceMissing(path.to_path_buf()));
        }
        if !path.is_dir() {
            return Err(PathError::WorkspaceNotDirectory(path.to_path_buf()));
        }
        let root = path
            .canonicalize()
            .map_err(|source| PathError::WorkspaceAccess {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(Self { root })
    }

    /// Canonical workspace root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves a path that must already exist, denying symlinks.
    pub fn resolve_existing(&self, relative: &Path) -> Result<PathBuf, PathError> {
        self.validate_relative(relative)?;
        self.reject_symlink_components(relative)?;

        let candidate = self.root.join(relative);
        let metadata = fs::symlink_metadata(&candidate).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                PathError::NotFound(candidate.clone())
            } else {
                PathError::Io {
                    path: candidate.clone(),
                    source,
                }
            }
        })?;
        if metadata.file_type().is_symlink() {
            return Err(PathError::Symlink(candidate));
        }

        let canonical = candidate.canonicalize().map_err(|source| PathError::Io {
            path: candidate.clone(),
            source,
        })?;
        if !canonical.starts_with(&self.root) {
            return Err(PathError::OutsideWorkspace(canonical));
        }
        Ok(canonical)
    }

    /// Resolves a path for writing. The parent must exist; the file may not.
    pub fn resolve_for_write(&self, relative: &Path) -> Result<PathBuf, PathError> {
        self.validate_relative(relative)?;
        if relative.as_os_str().is_empty() {
            return Err(PathError::Invalid(relative.to_path_buf()));
        }
        self.reject_symlink_components(relative)?;

        let candidate = self.root.join(relative);
        if candidate.exists() {
            let metadata = fs::symlink_metadata(&candidate).map_err(|source| PathError::Io {
                path: candidate.clone(),
                source,
            })?;
            if metadata.file_type().is_symlink() {
                return Err(PathError::Symlink(candidate));
            }
            if metadata.is_dir() {
                return Err(PathError::NotAFile(candidate));
            }
        }

        let parent = candidate
            .parent()
            .ok_or_else(|| PathError::Invalid(candidate.clone()))?;
        let canonical_parent = parent.canonicalize().map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                PathError::ParentMissing(parent.to_path_buf())
            } else {
                PathError::Io {
                    path: parent.to_path_buf(),
                    source,
                }
            }
        })?;
        if !canonical_parent.starts_with(&self.root) {
            return Err(PathError::OutsideWorkspace(canonical_parent));
        }

        let file_name = candidate
            .file_name()
            .ok_or_else(|| PathError::Invalid(candidate.clone()))?;
        let resolved = canonical_parent.join(file_name);
        if !resolved.starts_with(&self.root) {
            return Err(PathError::OutsideWorkspace(resolved));
        }
        Ok(resolved)
    }

    fn validate_relative(&self, relative: &Path) -> Result<(), PathError> {
        if relative.is_absolute() {
            return Err(PathError::AbsolutePath(relative.to_path_buf()));
        }
        for component in relative.components() {
            match component {
                Component::Normal(_) | Component::CurDir => {}
                Component::ParentDir => {
                    return Err(PathError::Traversal(relative.to_path_buf()));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(PathError::AbsolutePath(relative.to_path_buf()));
                }
            }
        }
        Ok(())
    }

    fn reject_symlink_components(&self, relative: &Path) -> Result<(), PathError> {
        let mut current = self.root.clone();
        for component in relative.components() {
            if let Component::Normal(part) = component {
                current.push(part);
                match fs::symlink_metadata(&current) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        return Err(PathError::Symlink(current));
                    }
                    Ok(_) => {}
                    Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                        // Non-existing components are validated by the canonical
                        // parent check in the caller.
                    }
                    Err(source) => {
                        return Err(PathError::Io {
                            path: current,
                            source,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn workspace() -> (tempfile::TempDir, WorkspaceBoundary) {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "fn main() {}").unwrap();
        let boundary = WorkspaceBoundary::new(dir.path()).unwrap();
        (dir, boundary)
    }

    #[test]
    fn resolves_existing_inside_workspace() {
        let (_dir, boundary) = workspace();
        let resolved = boundary.resolve_existing(Path::new("src/lib.rs")).unwrap();
        assert_eq!(
            resolved,
            boundary.root().join("src/lib.rs").canonicalize().unwrap()
        );
    }

    #[test]
    fn rejects_absolute_paths() {
        let (_dir, boundary) = workspace();
        assert!(matches!(
            boundary.resolve_existing(Path::new("/etc/passwd")),
            Err(PathError::AbsolutePath(_))
        ));
    }

    #[test]
    fn rejects_traversal() {
        let (_dir, boundary) = workspace();
        assert!(matches!(
            boundary.resolve_existing(Path::new("../outside")),
            Err(PathError::Traversal(_))
        ));
        assert!(matches!(
            boundary.resolve_for_write(Path::new("src/../../outside")),
            Err(PathError::Traversal(_))
        ));
    }

    #[test]
    fn missing_file_is_reported() {
        let (_dir, boundary) = workspace();
        assert!(matches!(
            boundary.resolve_existing(Path::new("nope.txt")),
            Err(PathError::NotFound(_))
        ));
    }

    #[test]
    fn write_target_may_not_exist_but_parent_must() {
        let (_dir, boundary) = workspace();
        let resolved = boundary.resolve_for_write(Path::new("src/new.rs")).unwrap();
        assert!(resolved.ends_with("src/new.rs"));
        assert!(matches!(
            boundary.resolve_for_write(Path::new("missing/new.rs")),
            Err(PathError::ParentMissing(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_file_is_denied() {
        let (dir, boundary) = workspace();
        std::os::unix::fs::symlink("src/lib.rs", dir.path().join("link.rs")).unwrap();
        assert!(matches!(
            boundary.resolve_existing(Path::new("link.rs")),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            boundary.resolve_for_write(Path::new("link.rs")),
            Err(PathError::Symlink(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_directory_is_denied() {
        let (dir, boundary) = workspace();
        std::os::unix::fs::symlink("src", dir.path().join("alias")).unwrap();
        assert!(matches!(
            boundary.resolve_existing(Path::new("alias/lib.rs")),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            boundary.resolve_for_write(Path::new("alias/new.rs")),
            Err(PathError::Symlink(_))
        ));
    }

    #[test]
    fn missing_workspace_is_rejected() {
        let dir = tempdir().unwrap();
        assert!(matches!(
            WorkspaceBoundary::new(dir.path().join("missing")),
            Err(PathError::WorkspaceMissing(_))
        ));
    }
}
