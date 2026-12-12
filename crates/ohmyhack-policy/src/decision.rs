//! Policy decisions.

use serde::{Deserialize, Serialize};

/// The result of deterministic policy evaluation.
///
/// `Allow` means the action is authorized as-is. `RequireApproval` means the
/// action is potentially permitted but a human (or configured gate) must decide
/// first. `Deny` means the action must never reach the executor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum PolicyDecision {
    Allow,
    Deny { reason: String },
    RequireApproval { reason: String },
}

impl PolicyDecision {
    /// Builds a denial with an audit-friendly reason.
    #[must_use]
    pub fn deny(reason: impl Into<String>) -> Self {
        Self::Deny {
            reason: reason.into(),
        }
    }

    /// Builds an approval requirement with an audit-friendly reason.
    #[must_use]
    pub fn require_approval(reason: impl Into<String>) -> Self {
        Self::RequireApproval {
            reason: reason.into(),
        }
    }

    /// Returns whether the action is allowed without further interaction.
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow)
    }

    /// Returns whether human approval is required.
    #[must_use]
    pub const fn requires_approval(&self) -> bool {
        matches!(self, Self::RequireApproval { .. })
    }

    /// Returns whether the action is denied.
    #[must_use]
    pub const fn is_denied(&self) -> bool {
        matches!(self, Self::Deny { .. })
    }

    /// Returns the reason for non-allow decisions.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Allow => None,
            Self::Deny { reason } | Self::RequireApproval { reason } => Some(reason),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_helpers_are_consistent() {
        assert!(PolicyDecision::Allow.is_allowed());
        assert!(PolicyDecision::deny("no").is_denied());
        assert!(PolicyDecision::require_approval("ask").requires_approval());
        assert_eq!(PolicyDecision::deny("no").reason(), Some("no"));
    }
}
