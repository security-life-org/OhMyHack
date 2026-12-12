//! MCP client contract.

use crate::error::McpError;
use async_trait::async_trait;
use ohmyhack_core::ToolOutput;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A tool advertised by an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Transport-independent MCP client.
///
/// Implementations must not mutate runtime policy. Every call is authorized by
/// the policy engine before it reaches this trait.
#[async_trait]
pub trait McpClient: Send + Sync + std::fmt::Debug {
    /// Stable server name from configuration.
    fn server_name(&self) -> &str;

    /// Lists tools exposed by the server.
    async fn list_tools(&self) -> Result<Vec<McpTool>, McpError>;

    /// Calls one tool. Arguments are already validated by the caller.
    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolOutput, McpError>;
}
