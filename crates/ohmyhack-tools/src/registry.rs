//! Deterministic tool registry with schema validation and bounded execution.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use ohmyhack_core::{ToolCall, ToolDefinition, ToolOutput};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::time::timeout;

/// Registry construction errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("tool name must not be empty")]
    EmptyName,
    #[error("tool `{0}` is already registered")]
    Duplicate(String),
    #[error("tool `{tool}` has an invalid definition: {message}")]
    InvalidDefinition { tool: String, message: String },
}

/// Result of a successful tool execution.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolExecution {
    pub tool: String,
    pub output: ToolOutput,
    pub duration_ms: u64,
}

/// Public information about a registered tool.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolInfo {
    pub definition: ToolDefinition,
    pub implemented: bool,
}

struct Entry {
    definition: ToolDefinition,
    tool: Option<Arc<dyn Tool>>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("name", &self.definition.name)
            .field("implemented", &self.tool.is_some())
            .finish()
    }
}

/// Registry of available tools.
#[derive(Debug, Default)]
pub struct ToolRegistry {
    entries: BTreeMap<String, Entry>,
    default_timeout: Duration,
}

impl ToolRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            default_timeout: Duration::from_secs(30),
        }
    }

    /// Overrides the default execution timeout.
    #[must_use]
    pub fn with_default_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    /// Registers a working tool.
    pub fn register(&mut self, tool: Arc<dyn Tool>) -> Result<(), RegistryError> {
        let definition = tool.definition();
        self.insert(definition, Some(tool))
    }

    /// Registers a definition without an implementation.
    pub fn register_stub(&mut self, definition: ToolDefinition) -> Result<(), RegistryError> {
        self.insert(definition, None)
    }

    fn insert(
        &mut self,
        definition: ToolDefinition,
        tool: Option<Arc<dyn Tool>>,
    ) -> Result<(), RegistryError> {
        let name = definition.name.trim();
        if name.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if self.entries.contains_key(name) {
            return Err(RegistryError::Duplicate(name.to_owned()));
        }
        if definition.description.trim().is_empty() {
            return Err(RegistryError::InvalidDefinition {
                tool: name.to_owned(),
                message: "description must not be empty".into(),
            });
        }
        if !definition.input_schema.is_object() {
            return Err(RegistryError::InvalidDefinition {
                tool: name.to_owned(),
                message: "input_schema must be a JSON object".into(),
            });
        }
        self.entries.insert(
            name.to_owned(),
            Entry {
                definition: definition.clone(),
                tool,
            },
        );
        Ok(())
    }

    /// Returns all tool infos sorted by name.
    #[must_use]
    pub fn list(&self) -> Vec<ToolInfo> {
        self.entries
            .values()
            .map(|entry| ToolInfo {
                definition: entry.definition.clone(),
                implemented: entry.tool.is_some(),
            })
            .collect()
    }

    /// Returns provider-visible definitions.
    #[must_use]
    pub fn definitions(&self) -> Vec<ToolDefinition> {
        self.entries
            .values()
            .map(|entry| entry.definition.clone())
            .collect()
    }

    /// Looks up a tool definition.
    #[must_use]
    pub fn definition(&self, name: &str) -> Option<&ToolDefinition> {
        self.entries.get(name).map(|entry| &entry.definition)
    }

    /// Returns whether a tool has an implementation.
    #[must_use]
    pub fn is_implemented(&self, name: &str) -> bool {
        self.entries
            .get(name)
            .is_some_and(|entry| entry.tool.is_some())
    }

    /// Returns the number of registered tools.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Validates and executes a tool call under timeout and cancellation.
    pub async fn execute(
        &self,
        call: &ToolCall,
        context: &ToolContext,
    ) -> Result<ToolExecution, ToolError> {
        let entry = self
            .entries
            .get(&call.name)
            .ok_or_else(|| ToolError::UnknownTool(call.name.clone()))?;
        validate_arguments(&entry.definition.input_schema, &call.arguments).map_err(|message| {
            ToolError::InvalidArguments {
                tool: call.name.clone(),
                message,
            }
        })?;

        let tool = entry.tool.as_ref().ok_or_else(|| {
            ToolError::not_implemented(&call.name, "this tool is scaffolded but not wired yet")
        })?;

        let duration = entry
            .definition
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(self.default_timeout);
        let started = Instant::now();
        let execution = tokio::select! {
            result = timeout(duration, tool.execute(call.arguments.clone(), context.clone())) => {
                result.map_err(|_| ToolError::Timeout {
                    tool: call.name.clone(),
                    millis: duration.as_millis(),
                })?
            }
            _ = context.cancel.cancelled() => {
                return Err(ToolError::Cancelled {
                    tool: call.name.clone(),
                });
            }
        }?;

        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(ToolExecution {
            tool: call.name.clone(),
            output: execution,
            duration_ms,
        })
    }
}

/// Validates top-level JSON-schema constraints used by built-in tools.
///
/// This is deliberately a subset: object/array/string/integer/number/boolean
/// types, `required`, and `additionalProperties: false`. Nested schemas are not
/// validated in Phase 0.
pub fn validate_arguments(schema: &Value, arguments: &Value) -> Result<(), String> {
    let expects_object = schema.get("type").and_then(Value::as_str) == Some("object");
    let Some(object) = arguments.as_object() else {
        if expects_object {
            return Err("arguments must be a JSON object".into());
        }
        return Ok(());
    };

    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            match object.get(key) {
                Some(Value::Null) | None => {
                    return Err(format!("missing required argument `{key}`"));
                }
                Some(_) => {}
            }
        }
    }

    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (key, value) in object {
            match properties.get(key) {
                Some(property_schema) => {
                    if let Some(expected) = property_schema.get("type").and_then(Value::as_str)
                        && !type_matches(expected, value)
                    {
                        return Err(format!("argument `{key}` must be of type {expected}"));
                    }
                }
                None => {
                    if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                        return Err(format!("unknown argument `{key}`"));
                    }
                }
            }
        }
    }
    Ok(())
}

fn type_matches(expected: &str, value: &Value) -> bool {
    match expected {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::{ToolCallId, ToolCategory, ToolOutput};
    use ohmyhack_executor::{FileSystem, WorkspaceBoundary};
    use serde_json::json;
    use std::path::Path;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio_util::sync::CancellationToken;

    struct EchoTool {
        timeout_ms: Option<u64>,
    }

    #[async_trait::async_trait]
    impl Tool for EchoTool {
        fn definition(&self) -> ToolDefinition {
            let mut definition = ToolDefinition::new(
                "echo",
                "Echo text",
                json!({
                    "type": "object",
                    "properties": {"text": {"type": "string"}},
                    "required": ["text"],
                    "additionalProperties": false
                }),
                ToolCategory::Other,
            );
            definition.timeout_ms = self.timeout_ms;
            definition
        }

        async fn execute(
            &self,
            input: Value,
            _context: ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::text(
                input["text"].as_str().unwrap_or_default().to_owned(),
            ))
        }
    }

    struct SlowTool;

    #[async_trait::async_trait]
    impl Tool for SlowTool {
        fn definition(&self) -> ToolDefinition {
            let mut definition = ToolDefinition::new(
                "slow",
                "Slow tool",
                json!({"type": "object"}),
                ToolCategory::Other,
            );
            definition.timeout_ms = Some(20);
            definition
        }

        async fn execute(
            &self,
            _input: Value,
            _context: ToolContext,
        ) -> Result<ToolOutput, ToolError> {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(ToolOutput::text("late"))
        }
    }

    fn context(root: &Path) -> ToolContext {
        let boundary = WorkspaceBoundary::new(root).unwrap();
        ToolContext::new(
            ohmyhack_core::SessionId::from("ses-test"),
            Arc::new(FileSystem::new(boundary, 4096)),
            CancellationToken::new(),
        )
    }

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall::new(ToolCallId::from("tc-1"), name, arguments)
    }

    #[tokio::test]
    async fn executes_registered_tool() {
        let dir = tempdir().unwrap();
        let mut registry = ToolRegistry::new();
        registry
            .register(Arc::new(EchoTool { timeout_ms: None }))
            .unwrap();
        let execution = registry
            .execute(
                &call("echo", json!({"text": "hello"})),
                &context(dir.path()),
            )
            .await
            .unwrap();
        assert_eq!(execution.output.as_text(), "hello");
    }

    #[test]
    fn duplicate_tools_are_rejected() {
        let mut registry = ToolRegistry::new();
        registry
            .register(Arc::new(EchoTool { timeout_ms: None }))
            .unwrap();
        assert!(matches!(
            registry.register(Arc::new(EchoTool { timeout_ms: None })),
            Err(RegistryError::Duplicate(_))
        ));
    }

    #[tokio::test]
    async fn invalid_arguments_are_rejected_before_execution() {
        let dir = tempdir().unwrap();
        let mut registry = ToolRegistry::new();
        registry
            .register(Arc::new(EchoTool { timeout_ms: None }))
            .unwrap();
        let error = registry
            .execute(&call("echo", json!({})), &context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidArguments { .. }));

        let error = registry
            .execute(
                &call("echo", json!({"text": "x", "extra": true})),
                &context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidArguments { .. }));
    }

    #[tokio::test]
    async fn unknown_tool_is_reported() {
        let dir = tempdir().unwrap();
        let registry = ToolRegistry::new();
        let error = registry
            .execute(&call("missing", json!({})), &context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::UnknownTool(_)));
    }

    #[tokio::test]
    async fn stubs_fail_explicitly() {
        let dir = tempdir().unwrap();
        let mut registry = ToolRegistry::new();
        registry
            .register_stub(ToolDefinition::new(
                "later",
                "Not ready",
                json!({"type": "object"}),
                ToolCategory::Other,
            ))
            .unwrap();
        let error = registry
            .execute(&call("later", json!({})), &context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::NotImplemented { .. }));
        assert!(!registry.is_implemented("later"));
    }

    #[tokio::test]
    async fn timeouts_are_enforced() {
        let dir = tempdir().unwrap();
        let mut registry = ToolRegistry::new();
        registry.register(Arc::new(SlowTool)).unwrap();
        let error = registry
            .execute(&call("slow", json!({})), &context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Timeout { .. }));
    }

    #[tokio::test]
    async fn pre_cancelled_context_aborts() {
        let dir = tempdir().unwrap();
        let mut registry = ToolRegistry::new();
        registry.register(Arc::new(SlowTool)).unwrap();
        let context = context(dir.path());
        context.cancel.cancel();
        let error = registry
            .execute(&call("slow", json!({})), &context)
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Cancelled { .. }));
    }

    #[test]
    fn schema_type_checks_work() {
        let schema = json!({
            "type": "object",
            "properties": {
                "name": {"type": "string"},
                "count": {"type": "integer"}
            },
            "required": ["name"]
        });
        assert!(validate_arguments(&schema, &json!({"name": "x", "count": 2})).is_ok());
        assert!(validate_arguments(&schema, &json!({"name": 2})).is_err());
        assert!(validate_arguments(&schema, &json!({"count": 2})).is_err());
    }
}
