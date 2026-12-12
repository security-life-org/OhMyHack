//! Tool contracts shared by the registry, the agent runtime, and providers.

use crate::id::ToolCallId;
use crate::message::ContentBlock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Functional grouping used by the UI and by policy defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Filesystem,
    Search,
    Shell,
    Git,
    Testing,
    Project,
    Mcp,
    Other,
}

impl ToolCategory {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filesystem => "filesystem",
            Self::Search => "search",
            Self::Shell => "shell",
            Self::Git => "git",
            Self::Testing => "testing",
            Self::Project => "project",
            Self::Mcp => "mcp",
            Self::Other => "other",
        }
    }
}

/// Broad permission classes a tool may require.
///
/// The policy engine maps these to concrete decisions; a tool never grants
/// itself permissions by declaring them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    ReadFilesystem,
    WriteFilesystem,
    DeleteFilesystem,
    ExecuteProcess,
    Network,
    GitWrite,
    Mcp,
}

/// Provider-visible definition of a tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub category: ToolCategory,
    #[serde(default)]
    pub permissions: Vec<PermissionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_bytes: Option<usize>,
}

impl ToolDefinition {
    /// Builds a definition with an empty permission list.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: Value,
        category: ToolCategory,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            input_schema,
            category,
            permissions: Vec::new(),
            timeout_ms: None,
            max_output_bytes: None,
        }
    }

    /// Adds a permission requirement.
    #[must_use]
    pub fn requiring(mut self, permissions: impl IntoIterator<Item = PermissionKind>) -> Self {
        self.permissions = permissions.into_iter().collect();
        self
    }

    /// Sets a default execution timeout in milliseconds.
    #[must_use]
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }

    /// Sets a default per-stream output cap in bytes.
    #[must_use]
    pub fn with_max_output_bytes(mut self, max_output_bytes: usize) -> Self {
        self.max_output_bytes = Some(max_output_bytes);
        self
    }
}

/// A model-requested tool invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: ToolCallId,
    pub name: String,
    pub arguments: Value,
}

impl ToolCall {
    /// Builds a tool call.
    #[must_use]
    pub fn new(id: ToolCallId, name: impl Into<String>, arguments: Value) -> Self {
        Self {
            id,
            name: name.into(),
            arguments,
        }
    }
}

/// Structured result returned by a tool implementation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolOutput {
    pub content: Vec<ContentBlock>,
    pub metadata: Value,
}

impl Default for ToolOutput {
    fn default() -> Self {
        Self {
            content: Vec::new(),
            metadata: json!({}),
        }
    }
}

impl ToolOutput {
    /// Creates a text result.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![ContentBlock::text(text)],
            metadata: json!({}),
        }
    }

    /// Creates a JSON result.
    #[must_use]
    pub fn json(value: Value) -> Self {
        Self {
            content: vec![ContentBlock::json(value)],
            metadata: json!({}),
        }
    }

    /// Attaches metadata to the result.
    #[must_use]
    pub fn with_metadata(mut self, metadata: Value) -> Self {
        self.metadata = metadata;
        self
    }

    /// Returns the concatenated text content.
    #[must_use]
    pub fn as_text(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let Some(text) = block.as_text() {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(text);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_helpers_preserve_text() {
        let output = ToolOutput::text("hello").with_metadata(json!({"lines": 1}));
        assert_eq!(output.as_text(), "hello");
        assert_eq!(output.metadata["lines"], 1);
    }

    #[test]
    fn definitions_serialize_to_provider_shape() {
        let definition = ToolDefinition::new(
            "read_file",
            "Read a file",
            json!({"type": "object"}),
            ToolCategory::Filesystem,
        )
        .requiring([PermissionKind::ReadFilesystem]);
        let value = serde_json::to_value(&definition).unwrap();
        assert_eq!(value["name"], "read_file");
        assert_eq!(value["permissions"][0], "read_filesystem");
        assert!(value.get("timeout_ms").is_none());
    }
}
