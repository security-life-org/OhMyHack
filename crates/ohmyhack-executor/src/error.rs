//! Executor error types.

use std::io;
use std::path::PathBuf;
use thiserror::Error;

/// Workspace containment errors.
#[derive(Debug, Error)]
pub enum PathError {
    #[error("workspace path does not exist: {0}")]
    WorkspaceMissing(PathBuf),
    #[error("workspace path is not a directory: {0}")]
    WorkspaceNotDirectory(PathBuf),
    #[error("failed to resolve workspace {path}: {source}")]
    WorkspaceAccess {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("absolute paths are not accepted here: {0}")]
    AbsolutePath(PathBuf),
    #[error("path traversal is not permitted: {0}")]
    Traversal(PathBuf),
    #[error("path does not exist: {0}")]
    NotFound(PathBuf),
    #[error("parent directory does not exist: {0}")]
    ParentMissing(PathBuf),
    #[error("symlink access is denied: {0}")]
    Symlink(PathBuf),
    #[error("path escapes the workspace: {0}")]
    OutsideWorkspace(PathBuf),
    #[error("path is not a regular file: {0}")]
    NotAFile(PathBuf),
    #[error("path is not a directory: {0}")]
    NotADirectory(PathBuf),
    #[error("invalid path: {0}")]
    Invalid(PathBuf),
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// File operation errors.
#[derive(Debug, Error)]
pub enum FileError {
    #[error(transparent)]
    Path(#[from] PathError),
    #[error("refusing to treat binary file as text: {0}")]
    BinaryFile(PathBuf),
    #[error("invalid UTF-8 in {0}")]
    NotUtf8(PathBuf),
    #[error("directory listing exceeded {0} entries")]
    ListingLimit(usize),
    #[error("failed to {operation} {path}: {source}")]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Process execution errors.
#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("executable must be an absolute path: {0}")]
    NotAbsolute(PathBuf),
    #[error("executable does not exist: {0}")]
    ProgramMissing(PathBuf),
    #[error("executable is not a file: {0}")]
    ProgramNotFile(PathBuf),
    #[error("working directory is not inside the workspace: {0}")]
    InvalidWorkingDirectory(PathBuf),
    #[error("environment variable `{0}` is not allowed")]
    EnvNotAllowed(String),
    #[error("process timed out after {millis} ms: {program}")]
    Timeout { program: PathBuf, millis: u128 },
    #[error("process cancelled: {0}")]
    Cancelled(PathBuf),
    #[error("failed to spawn process {program}: {source}")]
    Spawn {
        program: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed while waiting for process {program}: {source}")]
    Wait {
        program: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to capture process output: {0}")]
    Output(String),
    #[error(transparent)]
    Path(#[from] PathError),
}
