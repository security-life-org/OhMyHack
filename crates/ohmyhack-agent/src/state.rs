//! Pure agent state machine.
//!
//! The runtime never mutates phase fields directly. Every transition goes
//! through [`AgentState::apply`], which enforces ordering, iteration limits, and
//! tool-call caps. This keeps the control flow testable without a provider or a
//! filesystem.

use ohmyhack_core::AgentLimits;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Coarse lifecycle phase of one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPhase {
    Idle,
    Preparing,
    AwaitingModel,
    AwaitingApproval,
    ExecutingTools,
    Completed,
    Failed,
    Cancelled,
}

impl AgentPhase {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Preparing => "preparing",
            Self::AwaitingModel => "awaiting_model",
            Self::AwaitingApproval => "awaiting_approval",
            Self::ExecutingTools => "executing_tools",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Whether no further transition is expected.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Inputs that drive the state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentEvent {
    /// Run accepted; context preparation starts.
    Start,
    /// Session and context are ready.
    ContextReady,
    /// Provider returned a response with `tool_calls` requests.
    ModelResponded { tool_calls: u32 },
    /// Policy requires a human decision before executing tools.
    ApprovalRequested,
    /// Human (or configured gate) approved.
    ApprovalGranted,
    /// Human (or configured gate) denied; the model gets a denial tool result.
    ApprovalDenied,
    /// All tool results have been collected.
    ToolResults,
    /// Model produced a final answer.
    Complete,
    /// Unrecoverable error.
    Fail,
    /// User cancellation or shutdown.
    Cancel,
}

/// Invalid transition or exceeded limit.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TransitionError {
    #[error("event {event:?} is not valid in phase {phase:?}")]
    Invalid {
        phase: AgentPhase,
        event: AgentEvent,
    },
    #[error("iteration limit reached ({limit})")]
    IterationLimit { limit: u32 },
    #[error("tool call limit reached ({limit})")]
    ToolCallLimit { limit: u32 },
}

/// Counters and phase for one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentState {
    phase: AgentPhase,
    iterations: u32,
    tool_calls: u32,
    limits: AgentLimits,
}

impl AgentState {
    /// Creates an idle state with explicit limits.
    #[must_use]
    pub fn new(limits: AgentLimits) -> Self {
        Self {
            phase: AgentPhase::Idle,
            iterations: 0,
            tool_calls: 0,
            limits,
        }
    }

    /// Current phase.
    #[must_use]
    pub const fn phase(&self) -> AgentPhase {
        self.phase
    }

    /// Model round trips completed.
    #[must_use]
    pub const fn iterations(&self) -> u32 {
        self.iterations
    }

    /// Tool calls requested so far.
    #[must_use]
    pub const fn tool_calls(&self) -> u32 {
        self.tool_calls
    }

    /// Limits in effect.
    #[must_use]
    pub const fn limits(&self) -> AgentLimits {
        self.limits
    }

    /// Applies one event, enforcing ordering and limits.
    pub fn apply(&mut self, event: AgentEvent) -> Result<(), TransitionError> {
        if event == AgentEvent::Cancel && !self.phase.is_terminal() {
            self.phase = AgentPhase::Cancelled;
            return Ok(());
        }
        if self.phase.is_terminal() {
            return Err(TransitionError::Invalid {
                phase: self.phase,
                event,
            });
        }

        match (self.phase, event) {
            (AgentPhase::Idle, AgentEvent::Start) => {
                self.phase = AgentPhase::Preparing;
                Ok(())
            }
            (AgentPhase::Preparing, AgentEvent::ContextReady) => {
                self.phase = AgentPhase::AwaitingModel;
                Ok(())
            }
            (AgentPhase::AwaitingModel, AgentEvent::ModelResponded { tool_calls }) => {
                let iterations = self.iterations.saturating_add(1);
                if iterations > self.limits.max_iterations {
                    return Err(TransitionError::IterationLimit {
                        limit: self.limits.max_iterations,
                    });
                }
                self.iterations = iterations;

                if tool_calls == 0 {
                    return Ok(());
                }
                let total = self.tool_calls.saturating_add(tool_calls);
                if total > self.limits.max_tool_calls {
                    return Err(TransitionError::ToolCallLimit {
                        limit: self.limits.max_tool_calls,
                    });
                }
                self.tool_calls = total;
                self.phase = AgentPhase::ExecutingTools;
                Ok(())
            }
            (AgentPhase::ExecutingTools, AgentEvent::ApprovalRequested) => {
                self.phase = AgentPhase::AwaitingApproval;
                Ok(())
            }
            (AgentPhase::AwaitingApproval, AgentEvent::ApprovalGranted) => {
                self.phase = AgentPhase::ExecutingTools;
                Ok(())
            }
            (AgentPhase::AwaitingApproval, AgentEvent::ApprovalDenied) => {
                self.phase = AgentPhase::AwaitingModel;
                Ok(())
            }
            (AgentPhase::ExecutingTools, AgentEvent::ToolResults) => {
                self.phase = AgentPhase::AwaitingModel;
                Ok(())
            }
            (AgentPhase::AwaitingModel, AgentEvent::Complete) => {
                self.phase = AgentPhase::Completed;
                Ok(())
            }
            (_, AgentEvent::Fail) => {
                self.phase = AgentPhase::Failed;
                Ok(())
            }
            (phase, event) => Err(TransitionError::Invalid { phase, event }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AgentState {
        AgentState::new(AgentLimits {
            max_iterations: 3,
            max_tool_calls: 5,
            max_execution_seconds: 60,
        })
    }

    fn ready() -> AgentState {
        let mut state = state();
        state.apply(AgentEvent::Start).unwrap();
        state.apply(AgentEvent::ContextReady).unwrap();
        state
    }

    #[test]
    fn happy_path_reaches_completion() {
        let mut state = ready();
        assert_eq!(state.phase(), AgentPhase::AwaitingModel);

        state
            .apply(AgentEvent::ModelResponded { tool_calls: 2 })
            .unwrap();
        assert_eq!(state.phase(), AgentPhase::ExecutingTools);
        assert_eq!(state.tool_calls(), 2);

        state.apply(AgentEvent::ToolResults).unwrap();
        assert_eq!(state.phase(), AgentPhase::AwaitingModel);

        state
            .apply(AgentEvent::ModelResponded { tool_calls: 0 })
            .unwrap();
        state.apply(AgentEvent::Complete).unwrap();
        assert_eq!(state.phase(), AgentPhase::Completed);
        assert_eq!(state.iterations(), 2);
    }

    #[test]
    fn approval_roundtrip() {
        let mut state = ready();
        state
            .apply(AgentEvent::ModelResponded { tool_calls: 1 })
            .unwrap();
        state.apply(AgentEvent::ApprovalRequested).unwrap();
        assert_eq!(state.phase(), AgentPhase::AwaitingApproval);

        state.apply(AgentEvent::ApprovalGranted).unwrap();
        assert_eq!(state.phase(), AgentPhase::ExecutingTools);

        state.apply(AgentEvent::ToolResults).unwrap();
        state.apply(AgentEvent::ApprovalRequested).unwrap_err();
    }

    #[test]
    fn denial_returns_to_model() {
        let mut state = ready();
        state
            .apply(AgentEvent::ModelResponded { tool_calls: 1 })
            .unwrap();
        state.apply(AgentEvent::ApprovalRequested).unwrap();
        state.apply(AgentEvent::ApprovalDenied).unwrap();
        assert_eq!(state.phase(), AgentPhase::AwaitingModel);
    }

    #[test]
    fn invalid_ordering_is_rejected() {
        let mut state = state();
        let error = state.apply(AgentEvent::Complete).unwrap_err();
        assert!(matches!(error, TransitionError::Invalid { .. }));

        let mut state = ready();
        assert!(state.apply(AgentEvent::Start).is_err());
    }

    #[test]
    fn iteration_limit_is_enforced() {
        let mut state = ready();
        for _ in 0..3 {
            state
                .apply(AgentEvent::ModelResponded { tool_calls: 0 })
                .unwrap();
        }
        let error = state
            .apply(AgentEvent::ModelResponded { tool_calls: 0 })
            .unwrap_err();
        assert_eq!(error, TransitionError::IterationLimit { limit: 3 });
    }

    #[test]
    fn tool_call_limit_is_enforced() {
        let mut state = ready();
        let error = state
            .apply(AgentEvent::ModelResponded { tool_calls: 6 })
            .unwrap_err();
        assert_eq!(error, TransitionError::ToolCallLimit { limit: 5 });
        assert_eq!(state.tool_calls(), 0);
    }

    #[test]
    fn fail_and_cancel_are_terminal() {
        let mut state = ready();
        state.apply(AgentEvent::Fail).unwrap();
        assert!(state.phase().is_terminal());
        assert!(state.apply(AgentEvent::Cancel).is_err());

        let mut state = ready();
        state.apply(AgentEvent::Cancel).unwrap();
        assert_eq!(state.phase(), AgentPhase::Cancelled);
        assert!(state.apply(AgentEvent::Fail).is_err());
    }

    #[test]
    fn phases_have_stable_labels() {
        assert_eq!(AgentPhase::AwaitingApproval.as_str(), "awaiting_approval");
        assert!(AgentPhase::Completed.is_terminal());
        assert!(!AgentPhase::ExecutingTools.is_terminal());
    }
}
