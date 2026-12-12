//! SQLite-backed session store (`sqlite` feature).
//!
//! All queries use runtime-bound parameters. Foreign keys are enabled on every
//! connection. Secrets are never stored here; audit payloads are structured
//! JSON produced by the runtime after redaction.

use crate::error::SessionError;
use crate::models::{ApprovalRecord, MessageRecord, SessionRecord, ToolExecutionRecord};
use crate::schema::SCHEMA;
use crate::store::SessionStore;
use async_trait::async_trait;
use ohmyhack_core::{
    AgentStatus, AuditEvent, AuditEventKind, MessageId, MessageRole, SessionId, util::now_millis,
};
use serde_json::Value;
use sqlx::Row;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteRow,
};
use std::path::Path;
use std::time::Duration;

/// SQLite session store.
#[derive(Debug, Clone)]
pub struct SqliteSessionStore {
    pool: SqlitePool,
}

impl SqliteSessionStore {
    /// Opens (and migrates) a SQLite database file.
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                SessionError::Backend(format!(
                    "failed to create database directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(backend)?;
        sqlx::raw_sql(SCHEMA)
            .execute(&pool)
            .await
            .map_err(backend)?;
        Ok(Self { pool })
    }

    /// Opens a private in-memory database (single connection).
    pub async fn connect_in_memory() -> Result<Self, SessionError> {
        let options = SqliteConnectOptions::new()
            .filename(":memory:")
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(backend)?;
        sqlx::raw_sql(SCHEMA)
            .execute(&pool)
            .await
            .map_err(backend)?;
        Ok(Self { pool })
    }

    /// Underlying pool, exposed for operational diagnostics.
    #[must_use]
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

#[async_trait]
impl SessionStore for SqliteSessionStore {
    async fn create_session(&self, session: SessionRecord) -> Result<(), SessionError> {
        let result = sqlx::query(
            "INSERT INTO sessions
             (id, title, workspace_path, provider, model, created_at, updated_at, status)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(session.id.as_str())
        .bind(session.title.as_deref())
        .bind(session.workspace_path.to_string_lossy().as_ref())
        .bind(&session.provider)
        .bind(&session.model)
        .bind(session.created_at)
        .bind(session.updated_at)
        .bind(session.status.as_str())
        .execute(&self.pool)
        .await;

        match result {
            Ok(_) => Ok(()),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                Err(SessionError::Duplicate(session.id))
            }
            Err(error) => Err(backend(error)),
        }
    }

    async fn get_session(
        &self,
        session_id: &SessionId,
    ) -> Result<Option<SessionRecord>, SessionError> {
        let row = sqlx::query("SELECT * FROM sessions WHERE id = ?")
            .bind(session_id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(backend)?;
        row.as_ref().map(row_to_session).transpose()
    }

    async fn list_sessions(&self, limit: usize) -> Result<Vec<SessionRecord>, SessionError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = sqlx::query("SELECT * FROM sessions ORDER BY updated_at DESC LIMIT ?")
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(backend)?;
        rows.iter().map(row_to_session).collect()
    }

    async fn update_status(
        &self,
        session_id: &SessionId,
        status: AgentStatus,
    ) -> Result<(), SessionError> {
        let result = sqlx::query("UPDATE sessions SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(now_millis())
            .bind(session_id.as_str())
            .execute(&self.pool)
            .await
            .map_err(backend)?;
        if result.rows_affected() == 0 {
            return Err(SessionError::NotFound(session_id.clone()));
        }
        Ok(())
    }

    async fn append_message(
        &self,
        session_id: &SessionId,
        role: MessageRole,
        content: String,
    ) -> Result<MessageRecord, SessionError> {
        let mut transaction = self.pool.begin().await.map_err(backend)?;
        ensure_session(&mut transaction, session_id).await?;
        let sequence: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(sequence), 0) + 1 FROM messages WHERE session_id = ?",
        )
        .bind(session_id.as_str())
        .fetch_one(&mut *transaction)
        .await
        .map_err(backend)?;

        let record = MessageRecord {
            id: MessageId::new(),
            session_id: session_id.clone(),
            role,
            content,
            sequence,
            created_at: now_millis(),
        };
        sqlx::query(
            "INSERT INTO messages (id, session_id, role, content, sequence, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(record.id.as_str())
        .bind(record.session_id.as_str())
        .bind(record.role.as_str())
        .bind(&record.content)
        .bind(record.sequence)
        .bind(record.created_at)
        .execute(&mut *transaction)
        .await
        .map_err(backend)?;
        transaction.commit().await.map_err(backend)?;
        Ok(record)
    }

    async fn messages(&self, session_id: &SessionId) -> Result<Vec<MessageRecord>, SessionError> {
        let rows = sqlx::query("SELECT * FROM messages WHERE session_id = ? ORDER BY sequence ASC")
            .bind(session_id.as_str())
            .fetch_all(&self.pool)
            .await
            .map_err(backend)?;
        rows.iter().map(row_to_message).collect()
    }

    async fn record_tool_execution(&self, record: ToolExecutionRecord) -> Result<(), SessionError> {
        ensure_exists(&self.pool, &record.session_id).await?;
        let output_json = record
            .output_json
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| SessionError::InvalidData(error.to_string()))?;
        sqlx::query(
            "INSERT INTO tool_executions
             (id, session_id, tool_name, input_json, output_json, status, exit_code, duration_ms, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(record.id.as_str())
        .bind(record.session_id.as_str())
        .bind(&record.tool_name)
        .bind(
            serde_json::to_string(&record.input_json)
                .map_err(|error| SessionError::InvalidData(error.to_string()))?,
        )
        .bind(output_json)
        .bind(record.status.as_str())
        .bind(record.exit_code)
        .bind(record.duration_ms.and_then(|value| i64::try_from(value).ok()))
        .bind(record.created_at)
        .execute(&self.pool)
        .await
        .map_err(backend)?;
        Ok(())
    }

    async fn record_approval(&self, record: ApprovalRecord) -> Result<(), SessionError> {
        ensure_exists(&self.pool, &record.session_id).await?;
        sqlx::query(
            "INSERT INTO approvals (id, session_id, tool_name, decision, reason, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(record.id.as_str())
        .bind(record.session_id.as_str())
        .bind(&record.tool_name)
        .bind(record.decision.as_str())
        .bind(record.reason.as_deref())
        .bind(record.created_at)
        .execute(&self.pool)
        .await
        .map_err(backend)?;
        Ok(())
    }

    async fn append_audit_event(&self, event: AuditEvent) -> Result<(), SessionError> {
        if let Some(session_id) = &event.session_id {
            ensure_exists(&self.pool, session_id).await?;
        }
        sqlx::query(
            "INSERT INTO audit_events (id, session_id, event_type, payload_json, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(event.id.as_str())
        .bind(event.session_id.as_ref().map(SessionId::as_str))
        .bind(
            serde_json::to_string(&event.kind)
                .map_err(|error| SessionError::InvalidData(error.to_string()))?,
        )
        .bind(
            serde_json::to_string(&event.payload)
                .map_err(|error| SessionError::InvalidData(error.to_string()))?,
        )
        .bind(event.created_at)
        .execute(&self.pool)
        .await
        .map_err(backend)?;
        Ok(())
    }

    async fn audit_events(&self, session_id: &SessionId) -> Result<Vec<AuditEvent>, SessionError> {
        ensure_exists(&self.pool, session_id).await?;
        let rows =
            sqlx::query("SELECT * FROM audit_events WHERE session_id = ? ORDER BY created_at ASC")
                .bind(session_id.as_str())
                .fetch_all(&self.pool)
                .await
                .map_err(backend)?;
        rows.iter().map(row_to_audit_event).collect()
    }
}

async fn ensure_exists(pool: &SqlitePool, session_id: &SessionId) -> Result<(), SessionError> {
    let existing: Option<String> = sqlx::query_scalar("SELECT id FROM sessions WHERE id = ?")
        .bind(session_id.as_str())
        .fetch_optional(pool)
        .await
        .map_err(backend)?;
    if existing.is_none() {
        return Err(SessionError::NotFound(session_id.clone()));
    }
    Ok(())
}

async fn ensure_session(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    session_id: &SessionId,
) -> Result<(), SessionError> {
    let existing: Option<String> = sqlx::query_scalar("SELECT id FROM sessions WHERE id = ?")
        .bind(session_id.as_str())
        .fetch_optional(&mut **transaction)
        .await
        .map_err(backend)?;
    if existing.is_none() {
        return Err(SessionError::NotFound(session_id.clone()));
    }
    Ok(())
}

fn row_to_session(row: &SqliteRow) -> Result<SessionRecord, SessionError> {
    let status: String = row.try_get("status").map_err(backend)?;
    let status = AgentStatus::parse(&status)
        .ok_or_else(|| SessionError::InvalidData(format!("unknown session status: {status}")))?;
    Ok(SessionRecord {
        id: SessionId::from(row.try_get::<String, _>("id").map_err(backend)?),
        title: row.try_get("title").map_err(backend)?,
        workspace_path: row
            .try_get::<String, _>("workspace_path")
            .map_err(backend)?
            .into(),
        provider: row.try_get("provider").map_err(backend)?,
        model: row.try_get("model").map_err(backend)?,
        created_at: row.try_get("created_at").map_err(backend)?,
        updated_at: row.try_get("updated_at").map_err(backend)?,
        status,
    })
}

fn row_to_message(row: &SqliteRow) -> Result<MessageRecord, SessionError> {
    let role: String = row.try_get("role").map_err(backend)?;
    let role = MessageRole::parse(&role)
        .ok_or_else(|| SessionError::InvalidData(format!("unknown message role: {role}")))?;
    Ok(MessageRecord {
        id: MessageId::from(row.try_get::<String, _>("id").map_err(backend)?),
        session_id: SessionId::from(row.try_get::<String, _>("session_id").map_err(backend)?),
        role,
        content: row.try_get("content").map_err(backend)?,
        sequence: row.try_get("sequence").map_err(backend)?,
        created_at: row.try_get("created_at").map_err(backend)?,
    })
}

fn row_to_audit_event(row: &SqliteRow) -> Result<AuditEvent, SessionError> {
    let kind: String = row.try_get("event_type").map_err(backend)?;
    let kind: AuditEventKind = serde_json::from_str(&kind)
        .map_err(|error| SessionError::InvalidData(format!("unknown audit event: {error}")))?;
    let payload: String = row.try_get("payload_json").map_err(backend)?;
    let payload: Value = serde_json::from_str(&payload)
        .map_err(|error| SessionError::InvalidData(error.to_string()))?;
    Ok(AuditEvent {
        id: ohmyhack_core::AuditEventId::from(row.try_get::<String, _>("id").map_err(backend)?),
        session_id: row
            .try_get::<Option<String>, _>("session_id")
            .map_err(backend)?
            .map(SessionId::from),
        kind,
        payload,
        created_at: row.try_get("created_at").map_err(backend)?,
    })
}

fn backend(error: sqlx::Error) -> SessionError {
    SessionError::Backend(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ApprovalDecision;
    use serde_json::json;
    use tempfile::tempdir;

    async fn store() -> (tempfile::TempDir, SqliteSessionStore) {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ohmyhack.db");
        let store = SqliteSessionStore::connect(&path).await.unwrap();
        (dir, store)
    }

    #[tokio::test]
    async fn persists_and_reloads_sessions() {
        let (dir, store) = store().await;
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        assert_eq!(
            store.get_session(&session.id).await.unwrap(),
            Some(session.clone())
        );
        assert_eq!(store.list_sessions(10).await.unwrap().len(), 1);

        drop(store);
        let reopened = SqliteSessionStore::connect(dir.path().join("ohmyhack.db"))
            .await
            .unwrap();
        assert_eq!(
            reopened.get_session(&session.id).await.unwrap(),
            Some(session)
        );
    }

    #[tokio::test]
    async fn duplicate_ids_are_rejected() {
        let (_dir, store) = store().await;
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        assert!(matches!(
            store.create_session(session).await,
            Err(SessionError::Duplicate(_))
        ));
    }

    #[tokio::test]
    async fn messages_are_ordered_and_sequenced() {
        let (_dir, store) = store().await;
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();

        store
            .append_message(&session.id, MessageRole::User, "hello".into())
            .await
            .unwrap();
        store
            .append_message(&session.id, MessageRole::Assistant, "hi".into())
            .await
            .unwrap();
        let messages = store.messages(&session.id).await.unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].sequence, 1);
        assert_eq!(messages[1].sequence, 2);
    }

    #[tokio::test]
    async fn unknown_session_is_reported() {
        let (_dir, store) = store().await;
        let missing = SessionId::from("ses-missing");
        assert!(matches!(
            store
                .append_message(&missing, MessageRole::User, "x".into())
                .await,
            Err(SessionError::NotFound(_))
        ));
        assert!(matches!(
            store.update_status(&missing, AgentStatus::Running).await,
            Err(SessionError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn audit_events_roundtrip() {
        let (_dir, store) = store().await;
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        let event = AuditEvent::new(
            Some(session.id.clone()),
            AuditEventKind::ToolRequested,
            json!({"tool": "read_file"}),
        );
        store.append_audit_event(event.clone()).await.unwrap();
        let events = store.audit_events(&session.id).await.unwrap();
        assert_eq!(events, vec![event]);
    }

    #[tokio::test]
    async fn tool_and_approval_records_persist() {
        let (_dir, store) = store().await;
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        store
            .record_tool_execution(ToolExecutionRecord::new(
                session.id.clone(),
                "read_file",
                json!({"path": "README.md"}),
            ))
            .await
            .unwrap();
        store
            .record_approval(ApprovalRecord::new(
                session.id.clone(),
                "write_file",
                ApprovalDecision::Approved,
                Some("reviewed".into()),
            ))
            .await
            .unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tool_executions")
            .fetch_one(store.pool())
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn in_memory_store_works() {
        let store = SqliteSessionStore::connect_in_memory().await.unwrap();
        let session = SessionRecord::new("/tmp/ws", "mock", "mock-model");
        store.create_session(session.clone()).await.unwrap();
        assert!(store.get_session(&session.id).await.unwrap().is_some());
    }
}
