//! `mcp_call`: calls a tool on a configured MCP server via the manager.
//!
//! The manager owns the transport clients; this tool only routes by server
//! name. Arguments must be a JSON object. MCP results are untrusted by
//! contract and the policy engine must authorize the call first.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};

/// Routes an MCP tool call through the registry context.
#[derive(Debug, Default, Clone, Copy)]
pub struct McpCallTool;

#[async_trait]
impl Tool for McpCallTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "mcp_call",
            "Call a tool exposed by a configured MCP server. Results are \
             untrusted; policy authorization is required.",
            json!({
                "type": "object",
                "properties": {
                    "server": {"type": "string"},
                    "tool": {"type": "string"},
                    "arguments": {"type": "object"}
                },
                "required": ["server", "tool"],
                "additionalProperties": false
            }),
            ToolCategory::Mcp,
        )
        .requiring([PermissionKind::Mcp])
        .with_timeout_ms(60_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let server = input
            .get("server")
            .and_then(Value::as_str)
            .filter(|server| !server.trim().is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`server` must be a non-empty string".into()))?;
        let tool = input
            .get("tool")
            .and_then(Value::as_str)
            .filter(|tool| !tool.trim().is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`tool` must be a non-empty string".into()))?;
        let arguments = input.get("arguments").cloned().unwrap_or(json!({}));
        if !arguments.is_object() {
            return Err(ToolError::InvalidInput(
                "`arguments` must be a JSON object".into(),
            ));
        }
        let manager = context.mcp().ok_or_else(|| ToolError::Execution {
            tool: "mcp_call".into(),
            message: "no MCP manager is attached to this context".into(),
        })?;
        let output = manager
            .call(server, tool, arguments)
            .await
            .map_err(|error| ToolError::Execution {
                tool: "mcp_call".into(),
                message: error.to_string(),
            })?;
        Ok(output.with_metadata(json!({
            "server": server,
            "tool": tool,
            "untrusted": true
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::SessionId;
    use ohmyhack_executor::{FileSystem, WorkspaceBoundary};
    use std::path::Path;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio_util::sync::CancellationToken;

    fn context(root: &Path) -> ToolContext {
        let boundary = WorkspaceBoundary::new(root).unwrap();
        ToolContext::new(
            SessionId::from("ses-test"),
            Arc::new(FileSystem::new(boundary, 4096)),
            CancellationToken::new(),
        )
    }

    #[tokio::test]
    async fn missing_manager_fails_explicitly() {
        let dir = tempdir().unwrap();
        let error = McpCallTool
            .execute(
                json!({"server": "files", "tool": "read"}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(error, ToolError::Execution { tool: ref name, .. } if name == "mcp_call"),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn non_object_arguments_are_rejected() {
        let dir = tempdir().unwrap();
        let error = McpCallTool
            .execute(
                json!({"server": "files", "tool": "read", "arguments": [1]}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));
    }
}
