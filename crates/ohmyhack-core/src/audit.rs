//! Audit event types.
//!
//! Audit records are intentionally append-only and JSON payload based. They
//! must never contain API keys, tokens, or raw secrets: callers are responsible
//! for redacting payloads before persisting them.

use crate::id::{AuditEventId, SessionId};
use crate::util::now_millis;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Categories of auditable events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventKind {
    SessionStarted,
    SessionEnded,
    ContextBuilt,
    ContextCompacted,
    ModelRequested,
    ModelResponded,
    ToolRequested,
    PolicyEvaluated,
    ApprovalRequested,
    ApprovalGranted,
    ApprovalDenied,
    ToolStarted,
    ToolCompleted,
    ToolFailed,
    ProcessExecuted,
    FileWritten,
    Error,
}

/// A persisted audit record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: AuditEventId,
    pub session_id: Option<SessionId>,
    pub kind: AuditEventKind,
    pub payload: Value,
    pub created_at: i64,
}

impl AuditEvent {
    /// Creates an event with the current timestamp.
    #[must_use]
    pub fn new(session_id: Option<SessionId>, kind: AuditEventKind, payload: Value) -> Self {
        Self {
            id: AuditEventId::new(),
            session_id,
            kind,
            payload,
            created_at: now_millis(),
        }
    }

    /// Creates an event without additional payload.
    #[must_use]
    pub fn bare(session_id: Option<SessionId>, kind: AuditEventKind) -> Self {
        Self::new(session_id, kind, json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_has_timestamp_and_payload() {
        let session = SessionId::from("ses-test");
        let event = AuditEvent::new(
            Some(session.clone()),
            AuditEventKind::ToolRequested,
            json!({"tool": "read_file"}),
        );
        assert_eq!(event.session_id, Some(session));
        assert_eq!(event.payload["tool"], "read_file");
        assert!(event.created_at > 0);
    }
}
