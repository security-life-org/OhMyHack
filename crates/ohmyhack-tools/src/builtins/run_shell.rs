//! `run_shell`: restricted process execution as a tool.
//!
//! The model supplies a program path, argument array, and optional workspace
//! cwd. There is no shell string, no PATH lookup, and no inherited secrets:
//! the environment is rebuilt from the executor allowlist. The request must
//! pass policy (`ShellCommand` category) before it reaches this tool.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_executor::{EnvPolicy, ProcessExecutor, ProcessSpec};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_ARGS: usize = 64;
const MAX_ARG_BYTES: usize = 8_192;
const MAX_TIMEOUT_SECS: u64 = 600;

/// Runs an explicit executable with bounded output.
#[derive(Debug, Default, Clone, Copy)]
pub struct RunShellTool;

#[async_trait]
impl Tool for RunShellTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "run_shell",
            "Run an explicit executable with an argument array. No shell \
             string, no PATH lookup: `program` must be absolute. The cwd \
             stays inside the workspace and the environment is cleared then \
             rebuilt from an allowlist. Requires approval.",
            json!({
                "type": "object",
                "properties": {
                    "program": {"type": "string", "description": "Absolute executable path"},
                    "args": {"type": "array", "items": {"type": "string"}, "description": "Argument array (max 64)"},
                    "cwd": {"type": "string", "description": "Workspace-relative working directory"},
                    "timeout_secs": {"type": "integer", "description": "Wall-clock timeout in seconds (max 600)"}
                },
                "required": ["program"],
                "additionalProperties": false
            }),
            ToolCategory::Shell,
        )
        .requiring([PermissionKind::ExecuteProcess])
        .with_timeout_ms(600_000)
        .with_max_output_bytes(1_048_576)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let program = input
            .get("program")
            .and_then(Value::as_str)
            .filter(|program| !program.trim().is_empty())
            .ok_or_else(|| {
                ToolError::InvalidInput("`program` must be a non-empty string".into())
            })?;
        let args: Vec<String> = match input.get("args") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => {
                if items.len() > MAX_ARGS {
                    return Err(ToolError::InvalidInput(format!(
                        "`args` exceeds the {MAX_ARGS} argument cap"
                    )));
                }
                items
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .filter(|arg| arg.len() <= MAX_ARG_BYTES)
                            .map(str::to_owned)
                            .ok_or_else(|| {
                                ToolError::InvalidInput(
                                    "`args` must be strings under 8 KiB each".into(),
                                )
                            })
                    })
                    .collect::<Result<_, _>>()?
            }
            Some(_) => {
                return Err(ToolError::InvalidInput(
                    "`args` must be an array of strings".into(),
                ));
            }
        };
        let timeout_secs = input
            .get("timeout_secs")
            .and_then(Value::as_u64)
            .unwrap_or(120)
            .clamp(1, MAX_TIMEOUT_SECS);
        let cwd = input
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|cwd| !cwd.trim().is_empty())
            .map(PathBuf::from);

        let executor = ProcessExecutor::new(
            context.filesystem.boundary().clone(),
            EnvPolicy::default(),
            Duration::from_secs(120),
            Duration::from_secs(MAX_TIMEOUT_SECS),
            1_048_576,
        );
        let mut spec = ProcessSpec::new(Path::new(program))
            .with_args(args)
            .with_timeout(Duration::from_secs(timeout_secs))
            .with_cancel(context.cancel.clone());
        if let Some(cwd) = cwd {
            spec = spec.with_cwd(cwd);
        }
        let output = executor.execute(&spec).await.map_err(|error| match error {
            ohmyhack_executor::ProcessError::Timeout { millis, .. } => ToolError::Timeout {
                tool: "run_shell".into(),
                millis,
            },
            ohmyhack_executor::ProcessError::Cancelled(_) => ToolError::Cancelled {
                tool: "run_shell".into(),
            },
            other => ToolError::Execution {
                tool: "run_shell".into(),
                message: other.to_string(),
            },
        })?;

        let mut text = String::new();
        if !output.stdout.is_empty() {
            text.push_str(&output.stdout);
        }
        if !output.stderr.is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str("--- stderr ---\n");
            text.push_str(&output.stderr);
        }
        if text.trim().is_empty() {
            text.push_str("(no output)\n");
        }
        Ok(ToolOutput::text(text).with_metadata(json!({
            "program": program,
            "exit_code": output.exit_code,
            "success": output.success(),
            "stdout_truncated": output.stdout_truncated,
            "stderr_truncated": output.stderr_truncated,
            "duration_ms": output.duration_ms
        })))
    }
}
