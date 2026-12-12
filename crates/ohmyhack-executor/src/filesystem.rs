//! Bounded filesystem operations confined to a workspace boundary.

use crate::boundary::WorkspaceBoundary;
use crate::error::{FileError, PathError};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Result of a bounded text read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadResult {
    pub path: PathBuf,
    pub content: String,
    pub bytes_read: usize,
    pub total_bytes: u64,
    pub truncated: bool,
}

/// Result of an atomic write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteResult {
    pub path: PathBuf,
    pub bytes_written: usize,
}

/// Result of a file deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteResult {
    pub path: PathBuf,
    pub existed: bool,
}

/// Kind of a directory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
    Other,
}

/// Metadata for one directory entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntryInfo {
    pub path: PathBuf,
    pub name: String,
    pub kind: EntryKind,
    pub size: Option<u64>,
}

/// Workspace-confined filesystem operations.
#[derive(Debug, Clone)]
pub struct FileSystem {
    boundary: WorkspaceBoundary,
    max_read_bytes: usize,
    max_listing_entries: usize,
}

impl FileSystem {
    /// Builds a filesystem facade with a read cap.
    #[must_use]
    pub fn new(boundary: WorkspaceBoundary, max_read_bytes: usize) -> Self {
        Self {
            boundary,
            max_read_bytes: max_read_bytes.max(1),
            max_listing_entries: 1_000,
        }
    }

    /// Workspace boundary in use.
    #[must_use]
    pub fn boundary(&self) -> &WorkspaceBoundary {
        &self.boundary
    }

    /// Reads a text file, truncating at the configured cap.
    pub fn read_text(&self, path: &Path) -> Result<ReadResult, FileError> {
        let resolved = self.boundary.resolve_existing(path)?;
        let metadata = fs::metadata(&resolved).map_err(|source| FileError::Io {
            operation: "stat",
            path: resolved.clone(),
            source,
        })?;
        if !metadata.is_file() {
            return Err(PathError::NotAFile(resolved).into());
        }

        let file = File::open(&resolved).map_err(|source| FileError::Io {
            operation: "open",
            path: resolved.clone(),
            source,
        })?;
        let limit = self.max_read_bytes;
        let mut buffer = Vec::with_capacity(limit.min(64 * 1024));
        file.take(u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1))
            .read_to_end(&mut buffer)
            .map_err(|source| FileError::Io {
                operation: "read",
                path: resolved.clone(),
                source,
            })?;

        let truncated = buffer.len() > limit;
        if truncated {
            buffer.truncate(limit);
        }
        if buffer.contains(&0) {
            return Err(FileError::BinaryFile(resolved));
        }

        let content = String::from_utf8_lossy(&buffer).into_owned();
        Ok(ReadResult {
            path: resolved,
            content,
            bytes_read: buffer.len(),
            total_bytes: metadata.len(),
            truncated,
        })
    }

    /// Lists entries up to `depth` levels (1 means direct children only).
    pub fn list_directory(
        &self,
        path: &Path,
        depth: usize,
    ) -> Result<Vec<DirEntryInfo>, FileError> {
        let start = self.boundary.resolve_existing(path)?;
        if !start.is_dir() {
            return Err(PathError::NotADirectory(start).into());
        }
        let depth = depth.clamp(1, 4);
        let mut entries = Vec::new();
        let mut queue = VecDeque::from([(start, 1usize)]);

        while let Some((directory, level)) = queue.pop_front() {
            let read_dir = fs::read_dir(&directory).map_err(|source| FileError::Io {
                operation: "read directory",
                path: directory.clone(),
                source,
            })?;
            for entry in read_dir {
                if entries.len() >= self.max_listing_entries {
                    return Err(FileError::ListingLimit(self.max_listing_entries));
                }
                let entry = entry.map_err(|source| FileError::Io {
                    operation: "read entry",
                    path: directory.clone(),
                    source,
                })?;
                let entry_path = entry.path();
                let file_type = entry.file_type().map_err(|source| FileError::Io {
                    operation: "read file type",
                    path: entry_path.clone(),
                    source,
                })?;
                let kind = if file_type.is_symlink() {
                    EntryKind::Symlink
                } else if file_type.is_dir() {
                    EntryKind::Directory
                } else if file_type.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                let size = if kind == EntryKind::File {
                    entry.metadata().ok().map(|metadata| metadata.len())
                } else {
                    None
                };
                let relative = entry_path
                    .strip_prefix(self.boundary.root())
                    .unwrap_or(&entry_path)
                    .to_path_buf();
                let name = entry.file_name().to_string_lossy().into_owned();
                entries.push(DirEntryInfo {
                    path: relative,
                    name,
                    kind,
                    size,
                });
                if kind == EntryKind::Directory && level < depth {
                    queue.push_back((entry_path, level + 1));
                }
            }
        }

        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    /// Atomically writes bytes to a workspace file via a temporary sibling.
    pub fn write_atomic(&self, path: &Path, contents: &[u8]) -> Result<WriteResult, FileError> {
        let resolved = self.boundary.resolve_for_write(path)?;
        let parent = resolved
            .parent()
            .ok_or_else(|| PathError::Invalid(resolved.clone()))?;
        let existing_permissions = fs::metadata(&resolved)
            .ok()
            .map(|metadata| metadata.permissions())
            .unwrap_or_else(default_permissions);

        let mut temporary = NamedTempFile::new_in(parent).map_err(|source| FileError::Io {
            operation: "create temporary file in",
            path: parent.to_path_buf(),
            source,
        })?;
        temporary
            .as_file()
            .set_permissions(existing_permissions)
            .map_err(|source| FileError::Io {
                operation: "set permissions on",
                path: resolved.clone(),
                source,
            })?;
        temporary
            .write_all(contents)
            .map_err(|source| FileError::Io {
                operation: "write",
                path: resolved.clone(),
                source,
            })?;
        temporary.flush().map_err(|source| FileError::Io {
            operation: "flush",
            path: resolved.clone(),
            source,
        })?;
        temporary
            .persist(&resolved)
            .map_err(|error| FileError::Io {
                operation: "persist",
                path: resolved.clone(),
                source: error.error,
            })?;

        Ok(WriteResult {
            path: resolved,
            bytes_written: contents.len(),
        })
    }

    /// Deletes a workspace file.
    ///
    /// Only regular files are accepted: symlinks and directories are refused so
    /// a model cannot unlink a link target outside the boundary. Missing files
    /// are validated for shape and reported with `existed: false` so retries
    /// stay idempotent.
    pub fn delete_file(&self, path: &Path) -> Result<DeleteResult, FileError> {
        match self.boundary.resolve_existing(path) {
            Ok(resolved) => {
                let metadata = fs::metadata(&resolved).map_err(|source| FileError::Io {
                    operation: "stat",
                    path: resolved.clone(),
                    source,
                })?;
                if !metadata.is_file() {
                    return Err(PathError::NotAFile(resolved).into());
                }
                fs::remove_file(&resolved).map_err(|source| FileError::Io {
                    operation: "delete",
                    path: resolved.clone(),
                    source,
                })?;
                Ok(DeleteResult {
                    path: resolved,
                    existed: true,
                })
            }
            Err(PathError::NotFound(candidate)) => Ok(DeleteResult {
                path: candidate,
                existed: false,
            }),
            Err(other) => Err(other.into()),
        }
    }
}

#[cfg(unix)]
fn default_permissions() -> fs::Permissions {
    use std::os::unix::fs::PermissionsExt;
    fs::Permissions::from_mode(0o644)
}

#[cfg(not(unix))]
fn default_permissions() -> fs::Permissions {
    fs::metadata(std::env::current_exe().unwrap_or_default())
        .map(|metadata| metadata.permissions())
        .unwrap_or_else(|_| fs::metadata(".").unwrap().permissions())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn filesystem() -> (tempfile::TempDir, FileSystem) {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/nested")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.path().join("src/nested/mod.rs"), "mod x;\n").unwrap();
        std::fs::write(dir.path().join("binary.bin"), [0u8, 1, 2, 3]).unwrap();
        let boundary = WorkspaceBoundary::new(dir.path()).unwrap();
        let filesystem = FileSystem::new(boundary, 64 * 1024);
        (dir, filesystem)
    }

    #[test]
    fn reads_text_with_metadata() {
        let (_dir, filesystem) = filesystem();
        let result = filesystem.read_text(Path::new("src/lib.rs")).unwrap();
        assert_eq!(result.content, "fn main() {}\n");
        assert!(!result.truncated);
        assert_eq!(result.bytes_read, 13);
    }

    #[test]
    fn truncates_large_reads() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("big.txt"), "a".repeat(100)).unwrap();
        let boundary = WorkspaceBoundary::new(dir.path()).unwrap();
        let filesystem = FileSystem::new(boundary, 10);
        let result = filesystem.read_text(Path::new("big.txt")).unwrap();
        assert_eq!(result.content.len(), 10);
        assert!(result.truncated);
        assert_eq!(result.total_bytes, 100);
    }

    #[test]
    fn binary_files_are_rejected() {
        let (_dir, filesystem) = filesystem();
        assert!(matches!(
            filesystem.read_text(Path::new("binary.bin")),
            Err(FileError::BinaryFile(_))
        ));
    }

    #[test]
    fn writes_atomically_and_overwrites() {
        let (_dir, filesystem) = filesystem();
        let result = filesystem
            .write_atomic(Path::new("src/generated.rs"), b"pub fn x() {}\n")
            .unwrap();
        assert_eq!(result.bytes_written, 14);
        let written = std::fs::read_to_string(&result.path).unwrap();
        assert_eq!(written, "pub fn x() {}\n");

        filesystem
            .write_atomic(Path::new("src/generated.rs"), b"updated")
            .unwrap();
        assert_eq!(std::fs::read_to_string(&result.path).unwrap(), "updated");
    }

    #[test]
    fn writes_outside_workspace_are_rejected() {
        let (_dir, filesystem) = filesystem();
        assert!(matches!(
            filesystem.write_atomic(Path::new("../escape.txt"), b"x"),
            Err(FileError::Path(PathError::Traversal(_)))
        ));
    }

    #[test]
    fn lists_direct_children_and_nested_levels() {
        let (_dir, filesystem) = filesystem();
        let entries = filesystem.list_directory(Path::new("."), 1).unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.name == "src" && entry.kind == EntryKind::Directory)
        );
        assert!(entries.iter().any(|entry| entry.name == "binary.bin"));

        let nested = filesystem.list_directory(Path::new("src"), 2).unwrap();
        assert!(
            nested
                .iter()
                .any(|entry| entry.path.ends_with("nested/mod.rs"))
        );
    }

    #[test]
    fn listing_a_file_is_rejected() {
        let (_dir, filesystem) = filesystem();
        assert!(matches!(
            filesystem.list_directory(Path::new("src/lib.rs"), 1),
            Err(FileError::Path(PathError::NotADirectory(_)))
        ));
    }

    #[test]
    fn deletes_regular_files_and_reports_missing() {
        let (_dir, filesystem) = filesystem();
        let deleted = filesystem.delete_file(Path::new("src/lib.rs")).unwrap();
        assert!(deleted.existed);
        let missing = filesystem.delete_file(Path::new("src/lib.rs")).unwrap();
        assert!(!missing.existed);
    }

    #[test]
    fn delete_refuses_directories_and_traversal() {
        let (_dir, filesystem) = filesystem();
        assert!(matches!(
            filesystem.delete_file(Path::new("src")),
            Err(FileError::Path(PathError::NotAFile(_)))
        ));
        assert!(matches!(
            filesystem.delete_file(Path::new("../escape.txt")),
            Err(FileError::Path(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_paths_are_denied_for_every_operation() {
        use std::os::unix::fs::symlink;
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("target.txt"), "secret").unwrap();
        symlink("target.txt", dir.path().join("link.txt")).unwrap();
        let boundary = WorkspaceBoundary::new(dir.path()).unwrap();
        let filesystem = FileSystem::new(boundary, 64 * 1024);

        assert!(matches!(
            filesystem.read_text(Path::new("link.txt")),
            Err(FileError::Path(PathError::Symlink(_)))
        ));
        assert!(matches!(
            filesystem.write_atomic(Path::new("link.txt"), b"x"),
            Err(FileError::Path(PathError::Symlink(_)))
        ));
        assert!(matches!(
            filesystem.delete_file(Path::new("link.txt")),
            Err(FileError::Path(PathError::Symlink(_)))
        ));
        // The link target outside the workspace is untouched.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("target.txt")).unwrap(),
            "secret"
        );
    }
}
