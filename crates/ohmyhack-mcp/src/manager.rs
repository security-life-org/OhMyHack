//! MCP tool aggregation.
//!
//! The manager owns clients keyed by server name. It never spawns processes;
//! transports are provided by the caller.

use crate::client::{McpClient, McpTool};
use crate::error::McpError;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Builds the provider-visible name for an MCP tool.
#[must_use]
pub fn tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{}__{}", sanitize(server), sanitize(tool))
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

/// Aggregates tools from registered MCP servers.
#[derive(Debug, Default)]
pub struct McpManager {
    clients: BTreeMap<String, Arc<dyn McpClient>>,
}

impl McpManager {
    /// Creates an empty manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a client, rejecting empty and duplicate server names.
    pub fn register(&mut self, client: Arc<dyn McpClient>) -> Result<(), McpError> {
        let name = client.server_name().trim().to_owned();
        if name.is_empty() {
            return Err(McpError::InvalidConfig(
                "MCP client server name must not be empty".into(),
            ));
        }
        if self.clients.contains_key(&name) {
            return Err(McpError::DuplicateServer(name));
        }
        self.clients.insert(name, client);
        Ok(())
    }

    /// Registered server names, sorted.
    #[must_use]
    pub fn servers(&self) -> Vec<String> {
        self.clients.keys().cloned().collect()
    }

    /// Number of registered servers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.clients.len()
    }

    /// Whether no server is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }

    /// Discovers tools from every registered server.
    ///
    /// A failing server fails the whole discovery: partial tool lists are worse
    /// than an explicit error because they hide broken integrations.
    pub async fn discover_tools(&self) -> Result<Vec<ToolDefinition>, McpError> {
        let mut definitions = Vec::new();
        for (server, client) in &self.clients {
            for tool in client.list_tools().await? {
                definitions.push(definition_for(server, &tool));
            }
        }
        definitions.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(definitions)
    }

    /// Calls a tool on a specific server.
    ///
    /// The tool must be advertised by the server at call time. Unknown servers
    /// and tools are rejected rather than forwarded blindly.
    pub async fn call_tool(
        &self,
        server: &str,
        tool: &str,
        arguments: Value,
    ) -> Result<ToolOutput, McpError> {
        let client = self
            .clients
            .get(server)
            .ok_or_else(|| McpError::ServerNotFound(server.to_owned()))?;
        let advertised = client
            .list_tools()
            .await?
            .iter()
            .any(|candidate| candidate.name == tool);
        if !advertised {
            return Err(McpError::ToolNotFound {
                server: server.to_owned(),
                tool: tool.to_owned(),
            });
        }
        client.call_tool(tool, arguments).await
    }
}

fn definition_for(server: &str, tool: &McpTool) -> ToolDefinition {
    ToolDefinition::new(
        tool_name(server, &tool.name),
        format!("[MCP:{server}] {}", tool.description),
        tool.input_schema.clone(),
        ToolCategory::Mcp,
    )
    .requiring([PermissionKind::Mcp])
    .with_timeout_ms(60_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use serde_json::json;

    #[derive(Debug)]
    struct TestClient {
        name: String,
        tools: Vec<McpTool>,
    }

    impl TestClient {
        fn new(name: &str, tools: &[(&str, &str)]) -> Self {
            Self {
                name: name.into(),
                tools: tools
                    .iter()
                    .map(|(tool, description)| McpTool {
                        name: (*tool).into(),
                        description: (*description).into(),
                        input_schema: json!({"type": "object"}),
                    })
                    .collect(),
            }
        }
    }

    #[async_trait]
    impl McpClient for TestClient {
        fn server_name(&self) -> &str {
            &self.name
        }

        async fn list_tools(&self) -> Result<Vec<McpTool>, McpError> {
            Ok(self.tools.clone())
        }

        async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolOutput, McpError> {
            Ok(ToolOutput::text(format!(
                "{}:{}:{}",
                self.name, tool, arguments
            )))
        }
    }

    #[tokio::test]
    async fn tools_are_namespaced_and_sorted() {
        let mut manager = McpManager::new();
        manager
            .register(Arc::new(TestClient::new(
                "zeta",
                &[("read", "Read a file")],
            )))
            .unwrap();
        manager
            .register(Arc::new(TestClient::new(
                "alpha",
                &[("search", "Search things"), ("list", "List things")],
            )))
            .unwrap();

        let tools = manager.discover_tools().await.unwrap();
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["mcp__alpha__list", "mcp__alpha__search", "mcp__zeta__read"]
        );
        assert!(
            tools
                .iter()
                .all(|tool| tool.permissions == vec![PermissionKind::Mcp])
        );
    }

    #[tokio::test]
    async fn calls_are_routed_by_server() {
        let mut manager = McpManager::new();
        manager
            .register(Arc::new(TestClient::new("alpha", &[("echo", "Echo")])))
            .unwrap();
        let output = manager
            .call_tool("alpha", "echo", json!({"text": "hi"}))
            .await
            .unwrap();
        assert!(output.as_text().starts_with("alpha:echo"));
    }

    #[tokio::test]
    async fn unknown_server_and_tool_are_rejected() {
        let mut manager = McpManager::new();
        manager
            .register(Arc::new(TestClient::new("alpha", &[("echo", "Echo")])))
            .unwrap();

        assert_eq!(
            manager
                .call_tool("missing", "echo", json!({}))
                .await
                .unwrap_err(),
            McpError::ServerNotFound("missing".into())
        );
        assert!(matches!(
            manager
                .call_tool("alpha", "nope", json!({}))
                .await
                .unwrap_err(),
            McpError::ToolNotFound { .. }
        ));
    }

    #[test]
    fn duplicate_and_empty_servers_are_rejected() {
        let mut manager = McpManager::new();
        manager
            .register(Arc::new(TestClient::new("alpha", &[])))
            .unwrap();
        assert_eq!(
            manager
                .register(Arc::new(TestClient::new("alpha", &[])))
                .unwrap_err(),
            McpError::DuplicateServer("alpha".into())
        );
        assert!(matches!(
            manager
                .register(Arc::new(TestClient::new("  ", &[])))
                .unwrap_err(),
            McpError::InvalidConfig(_)
        ));
    }

    #[test]
    fn names_are_sanitized() {
        assert_eq!(
            tool_name("my server", "read/file"),
            "mcp__my_server__read_file"
        );
    }
}
