//! `git_diff`: bounded read-only diffs.
//!
//! Calls `git diff --stat` and `git diff -- <path>` with fixed arguments. No
//! flag from the model reaches the command line as anything but a resolved
//! workspace-relative path, and `--` separates revisions from paths.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::util::truncate_utf8;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::path::Path;
use tokio::process::Command;

const MAX_DIFF_BYTES: usize = 256 * 1024;

/// Shows workspace diffs.
#[derive(Debug, Default, Clone, Copy)]
pub struct GitDiffTool;

#[async_trait]
impl Tool for GitDiffTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "git_diff",
            "Show `git diff --stat` or `git diff -- <path>`. Read-only; \
             bounded to 256 KiB with truncation flags. `staged: true` shows \
             the index instead of the working tree.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Optional workspace-relative path to restrict the diff"},
                    "staged": {"type": "boolean", "description": "Diff the index (default false)"}
                },
                "additionalProperties": false
            }),
            ToolCategory::Git,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(15_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty());
        let staged = input
            .get("staged")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        if let Some(path) = path {
            context
                .filesystem
                .boundary()
                .resolve_existing(Path::new(path))
                .map_err(|error| ToolError::Filesystem(error.into()))?;
        }

        let mut args = vec![
            "diff".to_owned(),
            "--no-color".to_owned(),
            "--stat".to_owned(),
        ];
        if staged {
            args.push("--cached".to_owned());
        }
        if let Some(path) = path {
            args.extend(["--".to_owned(), path.to_owned()]);
        }
        let mut command = Command::new("git");
        command
            .args(&args)
            .current_dir(context.workspace_root())
            .env_clear();
        let stat = run(command, "git_diff").await?;

        // Second call only when a full diff was requested via `path`.
        let mut diff = String::new();
        if let Some(path) = path {
            let mut args = vec!["diff".to_owned(), "--no-color".to_owned()];
            if staged {
                args.push("--cached".to_owned());
            }
            args.extend(["--".to_owned(), (*path).to_owned()]);
            let mut command = Command::new("git");
            command
                .args(&args)
                .current_dir(context.workspace_root())
                .env_clear();
            diff = run(command, "git_diff").await?;
        }

        let combined = if diff.is_empty() {
            stat
        } else {
            format!("{stat}\n{diff}")
        };
        let (slice, cut) = truncate_utf8(&combined, MAX_DIFF_BYTES);
        let mut text = slice.to_owned();
        if cut {
            text.push_str("\n…(truncated at 256 KiB)\n");
        }
        Ok(ToolOutput::text(text).with_metadata(json!({
            "staged": staged,
            "path": path,
            "truncated": cut
        })))
    }
}

async fn run(mut command: Command, tool: &str) -> Result<String, ToolError> {
    let output = command
        .output()
        .await
        .map_err(|error| ToolError::Execution {
            tool: tool.into(),
            message: format!("could not spawn git: {error}"),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ToolError::Execution {
            tool: tool.into(),
            message: format!("git diff failed: {}", stderr.trim()),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
