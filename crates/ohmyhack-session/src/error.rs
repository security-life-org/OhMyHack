//! Session persistence errors.

use ohmyhack_core::SessionId;
use thiserror::Error;

/// Errors returned by session stores.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("session already exists: {0}")]
    Duplicate(SessionId),
    #[error("session not found: {0}")]
    NotFound(SessionId),
    #[error("session backend error: {0}")]
    Backend(String),
    #[error("invalid persisted data: {0}")]
    InvalidData(String),
}
