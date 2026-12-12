//! Agent runtime.
//!
//! Provides:
//! - a fully tested, pure state machine ([`state`]),
//! - a real preparation path that creates a session, persists the prompt,
//!   scans the workspace, discovers project instructions, assembles a bounded
//!   context package, and writes audit events,
//! - an audited model/tool loop: provider calls are retried behind a circuit
//!   breaker, every tool call passes the policy engine and an approval gate,
//!   and denials are fed back to the model instead of executed.

pub mod error;
pub mod runtime;
pub mod state;

pub use error::AgentError;
pub use runtime::{AgentEngagement, AgentRuntime, RunPreparation};
pub use state::{AgentEvent, AgentPhase, AgentState, TransitionError};
