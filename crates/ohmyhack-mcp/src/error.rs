//! MCP errors.

use thiserror::Error;

/// Errors from MCP configuration, discovery, and tool calls.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum McpError {
    #[error("invalid MCP configuration: {0}")]
    InvalidConfig(String),
    #[error("MCP server `{0}` is already registered")]
    DuplicateServer(String),
    #[error("MCP server `{0}` is not registered")]
    ServerNotFound(String),
    #[error("MCP server `{server}` does not expose tool `{tool}`")]
    ToolNotFound { server: String, tool: String },
    #[error("MCP server `{server}` operation `{operation}` is not implemented yet")]
    NotImplemented { server: String, operation: String },
    #[error("MCP transport error for `{server}`: {message}")]
    Transport { server: String, message: String },
}
