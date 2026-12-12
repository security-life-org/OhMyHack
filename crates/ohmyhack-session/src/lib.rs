//! Session persistence.
//!
//! The [`SessionStore`] trait is the runtime boundary. Phase 0 ships a
//! deterministic in-memory store used by tests and by builds without the
//! `sqlite` feature. The SQLite backend lives behind `--features sqlite` and is
//! the intended production backend.
//!
//! API keys and raw secrets must never be written to session rows or audit
//! payloads.

pub mod error;
pub mod live;
pub mod memory;
pub mod models;
pub mod store;

#[cfg(feature = "sqlite")]
pub mod schema;
#[cfg(feature = "sqlite")]
pub mod sqlite;

pub use error::SessionError;
pub use memory::InMemoryStore;
pub use models::{
    ApprovalDecision, ApprovalRecord, MessageRecord, SessionRecord, ToolExecutionRecord,
    ToolExecutionStatus,
};
pub use store::SessionStore;

#[cfg(feature = "sqlite")]
pub use sqlite::SqliteSessionStore;
