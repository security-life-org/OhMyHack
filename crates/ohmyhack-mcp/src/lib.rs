//! Model Context Protocol integration.
//!
//! Phase 0 provides configuration validation, the [`McpClient`] contract, tool
//! aggregation with namespaced names (`mcp__server__tool`), and a stdio client
//! that fails closed with `NotImplemented`.
//!
//! Security properties enforced by the design:
//! - MCP tools are external trust boundaries and require the `Mcp` permission.
//! - Server names are validated and unique.
//! - Tool results are untrusted data; they enter context only as tool output.
//! - The transport (JSON-RPC over stdio) is Phase 3; nothing is spawned yet.

pub mod client;
pub mod config;
pub mod error;
pub mod manager;
pub mod stdio;

pub use client::{McpClient, McpTool};
pub use config::{McpConfig, McpServerConfig};
pub use error::McpError;
pub use manager::{McpManager, tool_name};
pub use stdio::StdioMcpClient;
