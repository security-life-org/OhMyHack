//! Session store contract.

use crate::error::SessionError;
use crate::models::{ApprovalRecord, MessageRecord, SessionRecord, ToolExecutionRecord};
use async_trait::async_trait;
use ohmyhack_core::{AgentStatus, AuditEvent, MessageRole, SessionId};

/// Persistence boundary for sessions, messages, tool executions, approvals, and
/// audit events.
#[async_trait]
pub trait SessionStore: Send + Sync {
    /// Creates a session, rejecting duplicate ids.
    async fn create_session(&self, session: SessionRecord) -> Result<(), SessionError>;

    /// Loads a session, if present.
    async fn get_session(
        &self,
        session_id: &SessionId,
    ) -> Result<Option<SessionRecord>, SessionError>;

    /// Lists sessions ordered by most recently updated.
    async fn list_sessions(&self, limit: usize) -> Result<Vec<SessionRecord>, SessionError>;

    /// Updates the lifecycle status of a session.
    async fn update_status(
        &self,
        session_id: &SessionId,
        status: AgentStatus,
    ) -> Result<(), SessionError>;

    /// Appends a message and assigns the next sequence number.
    async fn append_message(
        &self,
        session_id: &SessionId,
        role: MessageRole,
        content: String,
    ) -> Result<MessageRecord, SessionError>;

    /// Returns messages in sequence order.
    async fn messages(&self, session_id: &SessionId) -> Result<Vec<MessageRecord>, SessionError>;

    /// Persists a tool execution record.
    async fn record_tool_execution(&self, record: ToolExecutionRecord) -> Result<(), SessionError>;

    /// Persists an approval decision.
    async fn record_approval(&self, record: ApprovalRecord) -> Result<(), SessionError>;

    /// Appends an audit event.
    async fn append_audit_event(&self, event: AuditEvent) -> Result<(), SessionError>;

    /// Returns audit events for a session in creation order.
    async fn audit_events(&self, session_id: &SessionId) -> Result<Vec<AuditEvent>, SessionError>;
}
