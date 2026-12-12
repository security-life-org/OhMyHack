//! MCP server configuration.

use crate::error::McpError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Collection of configured MCP servers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct McpConfig {
    pub servers: Vec<McpServerConfig>,
}

/// One MCP server definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerConfig {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
}

const fn default_true() -> bool {
    true
}

impl McpServerConfig {
    /// Builds a stdio server definition.
    #[must_use]
    pub fn stdio(name: impl Into<String>, command: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            name: name.into(),
            command: Some(command.into()),
            args,
            env: BTreeMap::new(),
            enabled: true,
            timeout_seconds: None,
        }
    }

    /// Validates name, command, and environment variable names.
    pub fn validate(&self) -> Result<(), McpError> {
        if self.name.trim().is_empty() {
            return Err(McpError::InvalidConfig(
                "server name must not be empty".into(),
            ));
        }
        if self.name.contains("__") {
            return Err(McpError::InvalidConfig(format!(
                "server name `{}` must not contain `__` (reserved for tool namespacing)",
                self.name
            )));
        }
        let command = self.command.as_deref().unwrap_or_default().trim();
        if command.is_empty() {
            return Err(McpError::InvalidConfig(format!(
                "server `{}` requires a command",
                self.name
            )));
        }
        for key in self.env.keys() {
            if key.trim().is_empty() || key.contains('=') {
                return Err(McpError::InvalidConfig(format!(
                    "server `{}` has invalid environment variable name `{key}`",
                    self.name
                )));
            }
        }
        if self.timeout_seconds == Some(0) {
            return Err(McpError::InvalidConfig(format!(
                "server `{}` timeout must be greater than zero",
                self.name
            )));
        }
        Ok(())
    }
}

impl McpConfig {
    /// Builds an empty configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a server definition.
    #[must_use]
    pub fn with_server(mut self, server: McpServerConfig) -> Self {
        self.servers.push(server);
        self
    }

    /// Parses configuration from TOML.
    pub fn from_toml(raw: &str) -> Result<Self, McpError> {
        toml::from_str(raw).map_err(|error| McpError::InvalidConfig(error.to_string()))
    }

    /// Validates every enabled server and rejects duplicate names.
    pub fn validate(&self) -> Result<(), McpError> {
        let mut seen = BTreeSet::new();
        for server in self.servers.iter().filter(|server| server.enabled) {
            server.validate()?;
            if !seen.insert(server.name.trim().to_owned()) {
                return Err(McpError::DuplicateServer(server.name.clone()));
            }
        }
        Ok(())
    }

    /// Enabled servers sorted by name.
    #[must_use]
    pub fn enabled_servers(&self) -> Vec<&McpServerConfig> {
        let mut servers: Vec<&McpServerConfig> = self
            .servers
            .iter()
            .filter(|server| server.enabled)
            .collect();
        servers.sort_by(|a, b| a.name.cmp(&b.name));
        servers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_stdio_server_is_accepted() {
        let config = McpConfig::new().with_server(McpServerConfig::stdio(
            "files",
            "/usr/bin/mcp-files",
            vec!["--root".into(), ".".into()],
        ));
        config.validate().unwrap();
    }

    #[test]
    fn empty_and_duplicate_names_are_rejected() {
        let empty = McpServerConfig::stdio(" ", "/usr/bin/mcp", vec![]);
        assert!(matches!(empty.validate(), Err(McpError::InvalidConfig(_))));

        let config = McpConfig::new()
            .with_server(McpServerConfig::stdio("dup", "/usr/bin/mcp", vec![]))
            .with_server(McpServerConfig::stdio("dup", "/usr/bin/mcp", vec![]));
        assert_eq!(
            config.validate(),
            Err(McpError::DuplicateServer("dup".into()))
        );
    }

    #[test]
    fn reserved_separator_and_missing_command_are_rejected() {
        let reserved = McpServerConfig::stdio("a__b", "/usr/bin/mcp", vec![]);
        assert!(reserved.validate().is_err());

        let mut missing = McpServerConfig::stdio("x", "/usr/bin/mcp", vec![]);
        missing.command = None;
        assert!(missing.validate().is_err());
    }

    #[test]
    fn disabled_servers_are_ignored_by_validation() {
        let mut server = McpServerConfig::stdio("off", "", vec![]);
        server.enabled = false;
        let config = McpConfig::new().with_server(server);
        config.validate().unwrap();
        assert!(config.enabled_servers().is_empty());
    }

    #[test]
    fn toml_roundtrip() {
        let raw = r#"
[[servers]]
name = "files"
command = "/usr/bin/mcp-files"
args = ["--root", "."]
timeout_seconds = 30
"#;
        let config = McpConfig::from_toml(raw).unwrap();
        assert_eq!(config.servers.len(), 1);
        assert_eq!(config.servers[0].timeout_seconds, Some(30));
        config.validate().unwrap();
    }
}
