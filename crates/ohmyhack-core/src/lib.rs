//! Core domain types and shared contracts for ohmyhack.
//!
//! This crate intentionally stays lightweight: it must not depend on
//! application-level crates (providers, tools, policy, executor, ...).
//! Everything here is a plain data type or a pure helper so that it can be
//! embedded in every other subsystem without creating cycles.

pub mod agent;
pub mod audit;
pub mod config;
pub mod id;
pub mod logging;
pub mod message;
pub mod tool;
pub mod util;

pub use agent::{AgentLimits, AgentRequest, AgentResult, AgentStatus, TokenUsage};
pub use audit::{AuditEvent, AuditEventKind};
pub use id::{ApprovalId, AuditEventId, MessageId, SessionId, ToolCallId, ToolExecutionId};
pub use logging::{LogRecord, RunLogger};
pub use message::{ContentBlock, Message, MessageRole};
pub use tool::{PermissionKind, ToolCall, ToolCategory, ToolDefinition, ToolOutput};
