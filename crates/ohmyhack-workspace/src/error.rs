//! Workspace errors.

use std::io;
use std::path::PathBuf;
use thiserror::Error;

/// Errors from workspace discovery and scanning.
#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("workspace path does not exist: {0}")]
    Missing(PathBuf),
    #[error("workspace path is not a directory: {0}")]
    NotDirectory(PathBuf),
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to scan {path}: {message}")]
    Scan { path: PathBuf, message: String },
    #[error("walk exceeded the entry limit")]
    EntryLimit,
}
