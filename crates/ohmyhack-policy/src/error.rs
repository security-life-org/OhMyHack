//! Policy construction errors.

use std::io;
use std::path::PathBuf;
use thiserror::Error;

/// Errors that prevent a policy engine from being constructed.
#[derive(Debug, Error)]
pub enum PolicyError {
    #[error("workspace path does not exist: {0}")]
    WorkspaceMissing(PathBuf),
    #[error("workspace path is not a directory: {0}")]
    WorkspaceNotDirectory(PathBuf),
    #[error("failed to resolve workspace path {path}: {source}")]
    WorkspaceAccess {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
