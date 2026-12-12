//! Engagement scope registry, approval gate, and append-only audit ledger.
//!
//! This crate is the fail-closed foundation for bounded engagement automation.
//! It records what an operator is authorized to do and who approved each
//! action, but it never opens a network connection, executes a tool, or
//! contacts a target. Future executors must call [`gate::evaluate`] and verify
//! an approval before acting.
//!
//! Design rules:
//!
//! - An engagement is inert until it is explicitly accepted by the operator.
//! - Scope matching is exact: a domain target does not authorize subdomains,
//!   and an exclusion always wins.
//! - Every non-observational action needs a single-use approval token bound to
//!   one engagement, kind, target, method, and expiry.
//! - Every decision is appended to a hash-chained JSON Lines ledger. An
//!   invalid chain blocks further writes.
//! - State lives under `<workspace>/.ohmyhack/` and contains no secrets.

mod gate;
mod ledger;
mod model;
mod store;
mod target;

pub use gate::{ActionRequest, GateDecision, classify_tool, evaluate, validate_approval};
pub use ledger::{ApprovalRecord, Ledger, LedgerEntry, LedgerStatus};
pub use model::{
    Acceptance, ActionKind, Engagement, EngagementSummary, SCHEMA_VERSION, format_rfc3339,
    parse_rfc3339,
};
pub use store::EngagementStore;
pub use target::{RequestTarget, Target, TargetKind};

/// Generates an opaque, single-use approval token.
#[must_use]
pub fn new_approval_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Everything this crate can fail with.
#[derive(Debug, thiserror::Error)]
pub enum EngagementError {
    /// A field failed validation.
    #[error("invalid engagement field `{field}`: {reason}")]
    Invalid {
        /// Field name.
        field: &'static str,
        /// Why the value was rejected.
        reason: String,
    },
    /// The engagement file does not exist.
    #[error("engagement `{0}` was not found")]
    NotFound(String),
    /// The engagement already exists.
    #[error("engagement `{0}` already exists; pass --force to replace it")]
    Exists(String),
    /// The engagement was already accepted.
    #[error("engagement `{0}` is already accepted")]
    AlreadyAccepted(String),
    /// The engagement has not been accepted.
    #[error("engagement `{0}` is not accepted; review it and run `ohmyhack engagement accept {0}`")]
    NotAccepted(String),
    /// The current time is outside the authorized window.
    #[error("the engagement is outside its authorized time window")]
    OutsideWindow,
    /// The target is not authorized.
    #[error("target `{0}` is not in the authorized scope")]
    OutOfScope(String),
    /// The target matches an exclusion.
    #[error("target `{0}` matches an exclusion and is denied")]
    Excluded(String),
    /// The action kind is not allowed by the engagement.
    #[error("action `{0}` is not allowed by this engagement")]
    ActionNotAllowed(String),
    /// A non-observational action needs an approval token.
    #[error(
        "operator approval is required for this action; run `ohmyhack engagement approve` first"
    )]
    ApprovalRequired,
    /// The approval token cannot be used for this request.
    #[error("approval `{0}` is invalid: {1}")]
    InvalidApproval(String, String),
    /// The audit ledger chain is invalid.
    #[error("audit ledger is invalid at entry {index}: {reason}")]
    LedgerInvalid {
        /// Zero-based entry index.
        index: usize,
        /// Why the entry failed verification.
        reason: String,
    },
    /// The state directory or ledger could not be read or written safely.
    #[error("engagement storage error: {0}")]
    Storage(String),
    /// An IO operation failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Serialization or parsing failed.
    #[error("serialization error: {0}")]
    Serialization(String),
    /// A timestamp could not be parsed or formatted.
    #[error("time error: {0}")]
    Time(String),
}

pub(crate) fn invalid(field: &'static str, reason: impl Into<String>) -> EngagementError {
    EngagementError::Invalid {
        field,
        reason: reason.into(),
    }
}
