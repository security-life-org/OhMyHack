//! Agent request/status types and execution limits.

use crate::id::SessionId;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A user request to the agent runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRequest {
    pub session_id: SessionId,
    pub prompt: String,
    pub workspace: PathBuf,
}

impl AgentRequest {
    /// Builds a request for a workspace.
    #[must_use]
    pub fn new(session_id: SessionId, prompt: impl Into<String>, workspace: PathBuf) -> Self {
        Self {
            session_id,
            prompt: prompt.into(),
            workspace,
        }
    }
}

/// High-level lifecycle state of an agent session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Idle,
    Running,
    WaitingForApproval,
    Completed,
    Failed,
    Cancelled,
}

impl AgentStatus {
    /// Stable lowercase label used in persistence and audit records.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::WaitingForApproval => "waiting_for_approval",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses the persisted representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "idle" => Some(Self::Idle),
            "running" => Some(Self::Running),
            "waiting_for_approval" => Some(Self::WaitingForApproval),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// Returns whether the status is terminal.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Token accounting reported by a provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
}

impl TokenUsage {
    /// Total tokens consumed.
    #[must_use]
    pub const fn total(self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    /// Adds usage counters, saturating instead of overflowing.
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        Self {
            input_tokens: self.input_tokens.saturating_add(other.input_tokens),
            output_tokens: self.output_tokens.saturating_add(other.output_tokens),
        }
    }
}

/// Hard limits applied to a single agent run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentLimits {
    pub max_iterations: u32,
    pub max_tool_calls: u32,
    pub max_execution_seconds: u64,
}

impl Default for AgentLimits {
    fn default() -> Self {
        Self {
            max_iterations: 30,
            max_tool_calls: 100,
            max_execution_seconds: 1800,
        }
    }
}

/// Final result of an agent run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentResult {
    pub session_id: SessionId,
    pub status: AgentStatus,
    pub final_message: Option<String>,
    pub iterations: u32,
    pub tool_calls: u32,
    pub usage: TokenUsage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_roundtrip_and_terminality() {
        for status in [
            AgentStatus::Idle,
            AgentStatus::Running,
            AgentStatus::WaitingForApproval,
            AgentStatus::Completed,
            AgentStatus::Failed,
            AgentStatus::Cancelled,
        ] {
            assert_eq!(AgentStatus::parse(status.as_str()), Some(status));
        }
        assert!(AgentStatus::Completed.is_terminal());
        assert!(!AgentStatus::Running.is_terminal());
    }

    #[test]
    fn usage_merges_saturating() {
        let usage = TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
        };
        assert_eq!(usage.total(), 15);
        let merged = usage.merge(TokenUsage {
            input_tokens: 1,
            output_tokens: 2,
        });
        assert_eq!(merged.total(), 18);
    }
}
