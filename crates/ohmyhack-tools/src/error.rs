//! Tool errors.

use ohmyhack_executor::FileError;
use ohmyhack_workspace::WorkspaceError;
use thiserror::Error;

/// Errors returned by tool execution.
#[derive(Debug, Error)]
pub enum ToolError {
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("invalid arguments for `{tool}`: {message}")]
    InvalidArguments { tool: String, message: String },
    #[error("tool `{tool}` is not implemented yet: {detail}")]
    NotImplemented { tool: String, detail: String },
    #[error("tool `{tool}` timed out after {millis} ms")]
    Timeout { tool: String, millis: u128 },
    #[error("tool `{tool}` was cancelled")]
    Cancelled { tool: String },
    #[error("tool `{tool}` failed: {message}")]
    Execution { tool: String, message: String },
    #[error("filesystem error: {0}")]
    Filesystem(#[from] FileError),
    #[error("workspace error: {0}")]
    Workspace(#[from] WorkspaceError),
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

impl ToolError {
    /// Convenience constructor for stubs.
    #[must_use]
    pub fn not_implemented(tool: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::NotImplemented {
            tool: tool.into(),
            detail: detail.into(),
        }
    }
}
