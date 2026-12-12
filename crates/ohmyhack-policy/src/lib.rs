//! Deterministic policy engine.
//!
//! The policy engine is intentionally independent from model output and from
//! the tool implementations. It receives a typed [`action::PolicyAction`] and
//! returns a [`decision::PolicyDecision`]. A denied action must never reach the
//! executor, regardless of what the model asked for.
//!
//! Phase 0 status: path-boundary checks, sensitive-path denial, policy modes,
//! and approval gates are implemented and covered by security tests. Landlock
//! and seccomp confinement are Phase 3 work.

pub mod action;
pub mod approval;
pub mod decision;
pub mod engine;
pub mod error;

pub use action::{ActionCategory, ActionTarget, PolicyAction};
pub use approval::{AlwaysAllowGate, ApprovalGate, ApprovalOutcome, ApprovalRequest, DenyAllGate};
pub use decision::PolicyDecision;
pub use engine::{PolicyEngine, is_sensitive_path};
pub use error::PolicyError;
