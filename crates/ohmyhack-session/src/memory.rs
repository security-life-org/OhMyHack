//! In-memory session store.
//!
//! Used by tests, `cargo run` builds without the `sqlite` feature, and any
//! non-persistent automation. It enforces the same invariants as the SQLite
//! backend: unique ids, existing sessions for child records, and monotonic
//! message sequence numbers.

use crate::error::SessionError;
use crate::models::{ApprovalRecord, MessageRecord, SessionRecord, ToolExecutionRecord};
use crate::store::SessionStore;
use async_trait::async_trait;
use ohmyhack_core::{AgentStatus, AuditEvent, MessageId, MessageRole, SessionId, util::now_millis};
use std::collections::BTreeMap;
use tokio::sync::RwLock;

#[derive(Debug, Default)]
struct MemoryState {
    sessions: BTreeMap<String, SessionRecord>,
    messages: BTreeMap<String, Vec<MessageRecord>>,
    tool_executions: Vec<ToolExecutionRecord>,
    approvals: Vec<ApprovalRecord>,
    audit_events: Vec<AuditEvent>,
}

/// Non-persistent session store.
#[derive(Debug, Default)]
pub struct InMemoryStore {
    state: RwLock<MemoryState>,
}

impl InMemoryStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SessionStore for InMemoryStore {
    async fn create_session(&self, session: SessionRecord) -> Result<(), SessionError> {
        let mut state = self.state.write().await;
        if state.sessions.contains_key(session.id.as_str()) {
            return Err(SessionError::Duplicate(session.id));
        }
        state
            .messages
            .insert(session.id.as_str().to_owned(), Vec::new());
        state
            .sessions
            .insert(session.id.as_str().to_owned(), session);
        Ok(())
    }

    async fn get_session(
        &self,
        session_id: &SessionId,
    ) -> Result<Option<SessionRecord>, SessionError> {
        let state = self.state.read().await;
        Ok(state.sessions.get(session_id.as_str()).cloned())
    }

    async fn list_sessions(&self, limit: usize) -> Result<Vec<SessionRecord>, SessionError> {
        let state = self.state.read().await;
        let mut sessions: Vec<SessionRecord> = state.sessions.values().cloned().collect();
        sessions.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        sessions.truncate(limit);
        Ok(sessions)
    }

    async fn update_status(
        &self,
        session_id: &SessionId,
        status: AgentStatus,
    ) -> Result<(), SessionError> {
        let mut state = self.state.write().await;
        let session = state
            .sessions
            .get_mut(session_id.as_str())
            .ok_or_else(|| SessionError::NotFound(session_id.clone()))?;
        session.status = status;
        session.updated_at = now_millis();
        Ok(())
    }

    async fn append_message(
        &self,
        session_id: &SessionId,
        role: MessageRole,
        content: String,
    ) -> Result<MessageRecord, SessionError> {
        let mut state = self.state.write().await;
        if !state.sessions.contains_key(session_id.as_str()) {
            return Err(SessionError::NotFound(session_id.clone()));
        }
        let messages = state
            .messages
            .get_mut(session_id.as_str())
            .expect("session and message map are created together");
        let sequence = messages.len() as i64 + 1;
        let record = MessageRecord {
            id: MessageId::new(),
            session_id: session_id.clone(),
            role,
            content,
            sequence,
            created_at: now_millis(),
        };
        messages.push(record.clone());
        Ok(record)
    }

    async fn messages(&self, session_id: &SessionId) -> Result<Vec<MessageRecord>, SessionError> {
        let state = self.state.read().await;
        state
            .messages
            .get(session_id.as_str())
            .cloned()
            .ok_or_else(|| SessionError::NotFound(session_id.clone()))
    }

    async fn record_tool_execution(&self, record: ToolExecutionRecord) -> Result<(), SessionError> {
        let mut state = self.state.write().await;
        if !state.sessions.contains_key(record.session_id.as_str()) {
            return Err(SessionError::NotFound(record.session_id));
        }
        state.tool_executions.push(record);
        Ok(())
    }

    async fn record_approval(&self, record: ApprovalRecord) -> Result<(), SessionError> {
        let mut state = self.state.write().await;
        if !state.sessions.contains_key(record.session_id.as_str()) {
            return Err(SessionError::NotFound(record.session_id));
        }
        state.approvals.push(record);
        Ok(())
    }

    async fn append_audit_event(&self, event: AuditEvent) -> Result<(), SessionError> {
        let mut state = self.state.write().await;
        if let Some(session_id) = &event.session_id
            && !state.sessions.contains_key(session_id.as_str())
        {
            return Err(SessionError::NotFound(session_id.clone()));
        }
        state.audit_events.push(event);
        Ok(())
    }

    async fn audit_events(&self, session_id: &SessionId) -> Result<Vec<AuditEvent>, SessionError> {
        let state = self.state.read().await;
        if !state.sessions.contains_key(session_id.as_str()) {
            return Err(SessionError::NotFound(session_id.clone()));
        }
        Ok(state
            .audit_events
            .iter()
            .filter(|event| event.session_id.as_ref() == Some(session_id))
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApprovalDecision, ToolExecutionStatus};
    use ohmyhack_core::{AuditEvent, AuditEventKind};
    use serde_json::json;

    async fn store_with_session() -> (InMemoryStore, SessionRecord) {
        let store = InMemoryStore::new();
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        (store, session)
    }

    #[tokio::test]
    async fn creates_and_reads_sessions() {
        let (store, session) = store_with_session().await;
        assert_eq!(
            store.get_session(&session.id).await.unwrap(),
            Some(session.clone())
        );
        assert_eq!(store.list_sessions(10).await.unwrap(), vec![session]);
    }

    #[tokio::test]
    async fn duplicate_session_is_rejected() {
        let (store, session) = store_with_session().await;
        assert!(matches!(
            store.create_session(session).await,
            Err(SessionError::Duplicate(_))
        ));
    }

    #[tokio::test]
    async fn messages_get_monotonic_sequences() {
        let (store, session) = store_with_session().await;
        let first = store
            .append_message(&session.id, MessageRole::User, "hello".into())
            .await
            .unwrap();
        let second = store
            .append_message(&session.id, MessageRole::Assistant, "hi".into())
            .await
            .unwrap();
        assert_eq!(first.sequence, 1);
        assert_eq!(second.sequence, 2);
        assert_eq!(store.messages(&session.id).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn status_updates_are_persisted() {
        let (store, session) = store_with_session().await;
        store
            .update_status(&session.id, AgentStatus::Running)
            .await
            .unwrap();
        assert_eq!(
            store
                .get_session(&session.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            AgentStatus::Running
        );
    }

    #[tokio::test]
    async fn child_records_require_existing_session() {
        let store = InMemoryStore::new();
        let missing = SessionId::from("ses-missing");
        assert!(matches!(
            store
                .append_message(&missing, MessageRole::User, "x".into())
                .await,
            Err(SessionError::NotFound(_))
        ));
        assert!(matches!(
            store
                .record_tool_execution(ToolExecutionRecord::new(
                    missing.clone(),
                    "read_file",
                    json!({"path": "a"})
                ))
                .await,
            Err(SessionError::NotFound(_))
        ));
        assert!(matches!(
            store
                .record_approval(ApprovalRecord::new(
                    missing,
                    "shell",
                    ApprovalDecision::Denied,
                    None
                ))
                .await,
            Err(SessionError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn audit_events_are_filtered_by_session() {
        let (store, session) = store_with_session().await;
        store
            .append_audit_event(AuditEvent::bare(
                Some(session.id.clone()),
                AuditEventKind::SessionStarted,
            ))
            .await
            .unwrap();
        let events = store.audit_events(&session.id).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, AuditEventKind::SessionStarted);
    }

    #[tokio::test]
    async fn tool_status_labels_are_stable() {
        assert_eq!(ToolExecutionStatus::Succeeded.as_str(), "succeeded");
    }
}
