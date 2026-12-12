//! Exit codes and error surface for the CLI.
//!
//! Scripted callers can rely on these codes; they are stable.

use ohmyhack_agent::AgentError;
use ohmyhack_core::config::ConfigError;
use ohmyhack_engagement::EngagementError;
use ohmyhack_policy::PolicyError;
use ohmyhack_session::SessionError;
use ohmyhack_workspace::WorkspaceError;
use std::path::PathBuf;
use std::process::ExitCode as ProcessExitCode;
use thiserror::Error;

/// Stable process exit codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Success = 0,
    Failure = 1,
    Usage = 2,
    Config = 3,
    Policy = 4,
    NotImplemented = 5,
}

impl ExitCode {
    /// Numeric code passed to the process.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Converts into a process exit code.
    pub fn as_process(self) -> ProcessExitCode {
        ProcessExitCode::from(self.as_i32() as u8)
    }
}

/// Everything the CLI can fail with.
#[derive(Debug, Error)]
pub enum CliError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error(transparent)]
    Policy(#[from] PolicyError),
    #[error(
        "provider requests are disabled; set security.allow_provider_requests = true for a trusted provider"
    )]
    ProviderRequestsDisabled,
    #[error(transparent)]
    Provider(#[from] ohmyhack_provider::ProviderError),
    #[error(transparent)]
    Engagement(#[from] EngagementError),
    #[error(transparent)]
    Agent(#[from] AgentError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("workspace path does not exist: {0}")]
    WorkspaceMissing(PathBuf),
    #[error("not implemented yet: {0}")]
    NotImplemented(String),
    #[error("{0}")]
    Usage(String),
    #[error("{0}")]
    Message(String),
}

impl CliError {
    /// Exit code that best represents this failure.
    #[must_use]
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Config(_) | Self::Session(_) | Self::Workspace(_) | Self::Io(_) => {
                ExitCode::Failure
            }
            Self::Provider(_) => ExitCode::Failure,
            Self::Policy(_) | Self::ProviderRequestsDisabled => ExitCode::Policy,
            Self::Engagement(error) => match error {
                EngagementError::Invalid { .. }
                | EngagementError::NotFound(_)
                | EngagementError::Exists(_)
                | EngagementError::AlreadyAccepted(_) => ExitCode::Usage,
                EngagementError::NotAccepted(_)
                | EngagementError::OutsideWindow
                | EngagementError::OutOfScope(_)
                | EngagementError::Excluded(_)
                | EngagementError::ActionNotAllowed(_)
                | EngagementError::ApprovalRequired
                | EngagementError::InvalidApproval(_, _)
                | EngagementError::LedgerInvalid { .. } => ExitCode::Policy,
                EngagementError::Storage(_)
                | EngagementError::Io(_)
                | EngagementError::Serialization(_)
                | EngagementError::Time(_) => ExitCode::Failure,
            },
            Self::Agent(_) => ExitCode::Failure,
            Self::NotImplemented(_) => ExitCode::NotImplemented,
            Self::WorkspaceMissing(_) => ExitCode::Usage,
            Self::Usage(_) => ExitCode::Usage,
            Self::Message(_) => ExitCode::Failure,
        }
    }
}

/// Convenience result alias.
pub type CliResult<T> = Result<T, CliError>;
