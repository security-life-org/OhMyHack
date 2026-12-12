//! Persisted session records.

use ohmyhack_core::{
    AgentStatus, ApprovalId, MessageId, MessageRole, SessionId, ToolExecutionId, util::now_millis,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Metadata for one session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: SessionId,
    pub title: Option<String>,
    pub workspace_path: PathBuf,
    pub provider: String,
    pub model: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub status: AgentStatus,
}

impl SessionRecord {
    /// Creates a new active session with the current timestamp.
    #[must_use]
    pub fn new(
        workspace_path: impl Into<PathBuf>,
        provider: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        let now = now_millis();
        Self {
            id: SessionId::new(),
            title: None,
            workspace_path: workspace_path.into(),
            provider: provider.into(),
            model: model.into(),
            created_at: now,
            updated_at: now,
            status: AgentStatus::Idle,
        }
    }

    /// Sets a human-readable title.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// A persisted conversation message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: MessageId,
    pub session_id: SessionId,
    pub role: MessageRole,
    pub content: String,
    pub sequence: i64,
    pub created_at: i64,
}

/// Lifecycle of a tool execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolExecutionStatus {
    Requested,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Denied,
}

impl ToolExecutionStatus {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Denied => "denied",
        }
    }

    /// Parses the persisted representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "requested" => Some(Self::Requested),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "denied" => Some(Self::Denied),
            _ => None,
        }
    }
}

/// A persisted tool execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolExecutionRecord {
    pub id: ToolExecutionId,
    pub session_id: SessionId,
    pub tool_name: String,
    pub input_json: Value,
    pub output_json: Option<Value>,
    pub status: ToolExecutionStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub created_at: i64,
}

impl ToolExecutionRecord {
    /// Creates a requested tool execution.
    #[must_use]
    pub fn new(session_id: SessionId, tool_name: impl Into<String>, input: Value) -> Self {
        Self {
            id: ToolExecutionId::new(),
            session_id,
            tool_name: tool_name.into(),
            input_json: input,
            output_json: None,
            status: ToolExecutionStatus::Requested,
            exit_code: None,
            duration_ms: None,
            created_at: now_millis(),
        }
    }
}

/// Persisted approval decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approved,
    Denied,
    AutoApproved,
    AutoDenied,
}

impl ApprovalDecision {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::AutoApproved => "auto_approved",
            Self::AutoDenied => "auto_denied",
        }
    }

    /// Parses the persisted representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "approved" => Some(Self::Approved),
            "denied" => Some(Self::Denied),
            "auto_approved" => Some(Self::AutoApproved),
            "auto_denied" => Some(Self::AutoDenied),
            _ => None,
        }
    }
}

/// A persisted approval event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub id: ApprovalId,
    pub session_id: SessionId,
    pub tool_name: String,
    pub decision: ApprovalDecision,
    pub reason: Option<String>,
    pub created_at: i64,
}

impl ApprovalRecord {
    /// Creates an approval record with the current timestamp.
    #[must_use]
    pub fn new(
        session_id: SessionId,
        tool_name: impl Into<String>,
        decision: ApprovalDecision,
        reason: Option<String>,
    ) -> Self {
        Self {
            id: ApprovalId::new(),
            session_id,
            tool_name: tool_name.into(),
            decision,
            reason,
            created_at: now_millis(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_roundtrip() {
        for status in [
            ToolExecutionStatus::Requested,
            ToolExecutionStatus::Running,
            ToolExecutionStatus::Succeeded,
            ToolExecutionStatus::Failed,
            ToolExecutionStatus::Cancelled,
            ToolExecutionStatus::Denied,
        ] {
            assert_eq!(ToolExecutionStatus::parse(status.as_str()), Some(status));
        }
    }

    #[test]
    fn decisions_roundtrip() {
        for decision in [
            ApprovalDecision::Approved,
            ApprovalDecision::Denied,
            ApprovalDecision::AutoApproved,
            ApprovalDecision::AutoDenied,
        ] {
            assert_eq!(ApprovalDecision::parse(decision.as_str()), Some(decision));
        }
    }

    #[test]
    fn new_session_is_active_with_timestamps() {
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        assert_eq!(session.status, AgentStatus::Idle);
        assert!(session.created_at > 0);
        assert_eq!(session.created_at, session.updated_at);
    }
}
