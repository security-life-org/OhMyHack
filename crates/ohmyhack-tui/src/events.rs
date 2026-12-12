//! Agent event channel: runtime activity streamed into the TUI.
//!
//! The agent runtime never touches the terminal. It emits [`AgentEvent`]
//! values over an `mpsc` channel; the TUI drains them between key polls and
//! renders transcript lines, tool-call cards, and approval prompts. Approval
//! implements [`ohmyhack_policy::ApprovalGate`] by parking the runtime future
//! until the TUI resolves the matching request id.

use ohmyhack_policy::{ApprovalGate, ApprovalOutcome, ApprovalRequest};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Sequence number for one agent run; also used as approval correlation.
pub type RunId = u64;

/// Activity emitted by a running agent.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// Status line update, e.g. "model call 2/10".
    Status { run: RunId, text: String },
    /// Assistant text, streamed when a turn completes.
    AssistantText { run: RunId, text: String },
    /// A tool call started, with its redacted argument summary.
    ToolStarted {
        run: RunId,
        tool: String,
        summary: String,
    },
    /// A tool call finished.
    ToolFinished {
        run: RunId,
        tool: String,
        success: bool,
        duration_ms: u64,
    },
    /// The run produced a final answer.
    Completed { run: RunId, text: String },
    /// The run failed or was cancelled.
    Failed { run: RunId, message: String },
    /// An approval is required before the runtime may continue.
    ApprovalNeeded {
        run: RunId,
        id: RunId,
        tool: String,
        reason: String,
        target: String,
    },
    /// An approval was resolved; rendered as a transcript line.
    ApprovalResolved {
        run: RunId,
        id: RunId,
        approved: bool,
    },
}

/// Outcome sent back to the parked runtime future.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalAnswer {
    AllowOnce,
    Deny,
}

/// Shared approval registry: the TUI resolves ids produced by the runtime.
#[derive(Debug, Default)]
pub struct ApprovalHub {
    next: Mutex<RunId>,
    pending: Mutex<HashMap<RunId, oneshot::Sender<ApprovalAnswer>>>,
}

impl ApprovalHub {
    /// Creates an empty hub.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a fresh correlation id.
    pub fn allocate(&self) -> RunId {
        let mut next = self
            .next
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *next = next.saturating_add(1);
        *next
    }

    fn park(&self, id: RunId) -> oneshot::Receiver<ApprovalAnswer> {
        let (sender, receiver) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id, sender);
        receiver
    }

    /// Resolves a parked approval; unknown ids return `false`.
    pub fn resolve(&self, id: RunId, answer: ApprovalAnswer) -> bool {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id)
            .map(|sender| sender.send(answer).is_ok())
            .unwrap_or(false)
    }

    /// Number of parked approvals.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }
}

/// Gate that routes approval through the TUI event channel.
///
/// The gate emits [`AgentEvent::ApprovalNeeded`], parks the runtime on a
/// oneshot, and maps the TUI answer back. Dropped receivers (TUI closed)
/// fail closed to [`ApprovalOutcome::Denied`].
#[derive(Debug, Clone)]
pub struct ChannelApprovalGate {
    hub: Arc<ApprovalHub>,
    events: mpsc::UnboundedSender<AgentEvent>,
    run: RunId,
}

impl ChannelApprovalGate {
    /// Builds a gate for one run.
    #[must_use]
    pub fn new(
        hub: Arc<ApprovalHub>,
        events: mpsc::UnboundedSender<AgentEvent>,
        run: RunId,
    ) -> Self {
        Self { hub, events, run }
    }
}

#[async_trait::async_trait]
impl ApprovalGate for ChannelApprovalGate {
    async fn request_approval(&self, request: &ApprovalRequest) -> ApprovalOutcome {
        let id = self.hub.allocate();
        let target = serde_json::to_string(&request.action.target).unwrap_or_default();
        let event = AgentEvent::ApprovalNeeded {
            run: self.run,
            id,
            tool: request.tool.clone(),
            reason: request.reason.clone(),
            target,
        };
        if self.events.send(event).is_err() {
            return ApprovalOutcome::Denied;
        }
        let receiver = self.hub.park(id);
        match receiver.await {
            Ok(ApprovalAnswer::AllowOnce) => ApprovalOutcome::Approved,
            Ok(ApprovalAnswer::Deny) | Err(_) => ApprovalOutcome::Denied,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn gate_parks_until_the_hub_resolves() {
        let hub = Arc::new(ApprovalHub::new());
        let (events, mut inbox) = mpsc::unbounded_channel();
        let gate = ChannelApprovalGate::new(hub.clone(), events, 1);
        let request = ApprovalRequest::new(
            ohmyhack_core::SessionId::from("ses-1"),
            ohmyhack_policy::PolicyAction::category(
                "run_tests",
                ohmyhack_policy::ActionCategory::RunTests,
            ),
            "tests need approval",
        );
        let pending = tokio::spawn(async move { gate.request_approval(&request).await });
        let event = tokio::time::timeout(std::time::Duration::from_secs(2), inbox.recv())
            .await
            .unwrap()
            .unwrap();
        let (run, id) = match event {
            AgentEvent::ApprovalNeeded { run, id, .. } => (run, id),
            other => panic!("unexpected event: {other:?}"),
        };
        assert_eq!(run, 1);
        assert!(hub.resolve(id, ApprovalAnswer::AllowOnce));
        assert_eq!(pending.await.unwrap(), ApprovalOutcome::Approved);
    }

    #[tokio::test]
    async fn closed_receiver_fails_closed() {
        let hub = Arc::new(ApprovalHub::new());
        let (events, inbox) = mpsc::unbounded_channel();
        drop(inbox);
        let gate = ChannelApprovalGate::new(hub, events, 1);
        let request = ApprovalRequest::new(
            ohmyhack_core::SessionId::from("ses-1"),
            ohmyhack_policy::PolicyAction::category(
                "run_tests",
                ohmyhack_policy::ActionCategory::RunTests,
            ),
            "tests need approval",
        );
        assert_eq!(
            gate.request_approval(&request).await,
            ApprovalOutcome::Denied
        );
    }
}
