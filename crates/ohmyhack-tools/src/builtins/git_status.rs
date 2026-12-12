//! `git_status`: read-only working-tree status.
//!
//! Spawns the `git` binary found on `PATH` with a fixed argument list. This
//! deliberately bypasses the executor's absolute-program rule because PATH
//! lookup for this one well-known binary is the documented contract; policy
//! still classifies the call as `GitRead` and can deny it.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::fmt::Write as _;
use tokio::process::Command;

/// Reports `git status --short --branch` for the workspace.
#[derive(Debug, Default, Clone, Copy)]
pub struct GitStatusTool;

#[async_trait]
impl Tool for GitStatusTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "git_status",
            "Show `git status --short --branch` for the workspace. Read-only; \
             never stages or commits. Requires a git repository.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            ToolCategory::Git,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(15_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let _ = input;
        let output = Command::new("git")
            .args(["status", "--short", "--branch"])
            .current_dir(context.workspace_root())
            .env_clear()
            .output()
            .await
            .map_err(|error| ToolError::Execution {
                tool: "git_status".into(),
                message: format!("could not spawn git: {error}"),
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ToolError::Execution {
                tool: "git_status".into(),
                message: format!("git status failed: {}", stderr.trim()),
            });
        }
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        if text.trim().is_empty() {
            text.push_str("(clean working tree)\n");
        }
        let lines = text.lines().count();
        let _ = writeln!(text, "---\n{lines} line(s)");
        Ok(ToolOutput::text(text).with_metadata(json!({ "lines": lines })))
    }
}
