//! Agent errors.

use crate::state::TransitionError;
use ohmyhack_executor::PathError;
use ohmyhack_policy::PolicyError;
use ohmyhack_provider::ProviderError;
use ohmyhack_session::SessionError;
use ohmyhack_tools::{RegistryError, ToolError};
use ohmyhack_workspace::WorkspaceError;
use std::path::PathBuf;
use thiserror::Error;

/// Errors surfaced by the agent runtime.
#[derive(Debug, Error)]
pub enum AgentError {
    #[error("tool error: {0}")]
    Tool(String),
    #[error("agent runtime timed out: {0}")]
    Timeout(String),
    #[error("agent run was cancelled")]
    Cancelled,
    #[error(transparent)]
    Transition(#[from] TransitionError),
    #[error("workspace error: {0}")]
    Workspace(#[from] WorkspaceError),
    #[error("session error: {0}")]
    Session(#[from] SessionError),
    #[error("policy error: {0}")]
    Policy(#[from] PolicyError),
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("tool execution error: {0}")]
    ToolExecution(#[from] ToolError),
    #[error("tool registry error: {0}")]
    Registry(#[from] RegistryError),
    #[error("executor error: {0}")]
    Executor(#[from] PathError),
    #[error(
        "session {session} belongs to workspace {session_workspace}, not requested workspace {requested}"
    )]
    WorkspaceMismatch {
        session: String,
        session_workspace: PathBuf,
        requested: PathBuf,
    },
}
