//! Approval gates.
//!
//! A gate is the only component allowed to turn a `RequireApproval` decision
//! into an execution. Gates are intentionally asynchronous so a TUI dialog or a
//! remote approval service can be plugged in without changing the engine.

use crate::action::PolicyAction;
use async_trait::async_trait;
use ohmyhack_core::SessionId;
use serde::{Deserialize, Serialize};

/// A request for a human or policy-driven approval.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ApprovalRequest {
    pub session_id: SessionId,
    pub tool: String,
    pub action: PolicyAction,
    pub reason: String,
}

impl ApprovalRequest {
    /// Builds an approval request.
    #[must_use]
    pub fn new(session_id: SessionId, action: PolicyAction, reason: impl Into<String>) -> Self {
        Self {
            session_id,
            tool: action.tool.clone(),
            action,
            reason: reason.into(),
        }
    }
}

/// The outcome of an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOutcome {
    Approved,
    Denied,
}

impl ApprovalOutcome {
    /// Returns whether the action may proceed.
    #[must_use]
    pub const fn is_approved(self) -> bool {
        matches!(self, Self::Approved)
    }
}

/// Decides whether a `RequireApproval` action may execute.
#[async_trait]
pub trait ApprovalGate: Send + Sync {
    /// Requests a decision. Implementations must fail closed on errors/timeouts.
    async fn request_approval(&self, request: &ApprovalRequest) -> ApprovalOutcome;
}

/// Gate used in non-interactive mode: every approval is denied.
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllGate;

#[async_trait]
impl ApprovalGate for DenyAllGate {
    async fn request_approval(&self, _request: &ApprovalRequest) -> ApprovalOutcome {
        ApprovalOutcome::Denied
    }
}

/// Gate that approves everything.
///
/// This exists for tests and explicitly configured automation. It must not be
/// selected implicitly, because it defeats the purpose of approval boundaries.
#[derive(Debug, Default, Clone, Copy)]
pub struct AlwaysAllowGate;

#[async_trait]
impl ApprovalGate for AlwaysAllowGate {
    async fn request_approval(&self, _request: &ApprovalRequest) -> ApprovalOutcome {
        ApprovalOutcome::Approved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ActionCategory;

    fn request() -> ApprovalRequest {
        ApprovalRequest::new(
            SessionId::from("ses-test"),
            PolicyAction::path("write_file", ActionCategory::WriteFile, "src/lib.rs"),
            "workspace write",
        )
    }

    #[tokio::test]
    async fn deny_gate_fails_closed() {
        assert_eq!(
            DenyAllGate.request_approval(&request()).await,
            ApprovalOutcome::Denied
        );
    }

    #[tokio::test]
    async fn allow_gate_approves() {
        assert_eq!(
            AlwaysAllowGate.request_approval(&request()).await,
            ApprovalOutcome::Approved
        );
    }
}
