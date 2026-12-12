//! `write_file`: bounded atomic file write inside the workspace.
//!
//! Authorization stays with the policy engine: schema validation only checks
//! shape. The executor enforces the workspace boundary and uses an atomic
//! write via a temporary sibling file.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::path::Path;

/// Creates or fully overwrites a workspace file.
#[derive(Debug, Default, Clone, Copy)]
pub struct WriteFileTool;

const MAX_WRITE_BYTES: usize = 1024 * 1024;

#[async_trait]
impl Tool for WriteFileTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "write_file",
            "Create or fully overwrite a workspace file with UTF-8 text. The \
             write is atomic and capped at 1 MiB. Requires approval under the \
             default policy.",
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative path, e.g. notes/todo.md"
                    },
                    "content": {
                        "type": "string",
                        "description": "Full new file content (UTF-8, max 1 MiB)"
                    }
                },
                "required": ["path", "content"],
                "additionalProperties": false
            }),
            ToolCategory::Filesystem,
        )
        .requiring([PermissionKind::WriteFilesystem])
        .with_timeout_ms(10_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`path` must be a non-empty string".into()))?;
        let content = input
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::InvalidInput("`content` must be a string".into()))?;
        if content.len() > MAX_WRITE_BYTES {
            return Err(ToolError::InvalidInput(format!(
                "`content` exceeds the {MAX_WRITE_BYTES} byte cap"
            )));
        }

        let result = context
            .filesystem
            .write_atomic(Path::new(path), content.as_bytes())?;
        Ok(ToolOutput::text(format!(
            "wrote {} ({} bytes)",
            result.path.display(),
            result.bytes_written
        ))
        .with_metadata(json!({
            "path": result.path.to_string_lossy(),
            "bytes_written": result.bytes_written
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::SessionId;
    use ohmyhack_executor::{FileSystem, WorkspaceBoundary};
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
    async fn writes_and_overwrites() {
        let dir = tempdir().unwrap();
        let output = WriteFileTool
            .execute(
                json!({"path": "a.txt", "content": "hello"}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert_eq!(output.metadata["bytes_written"], 5);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
            "hello"
        );
        WriteFileTool
            .execute(
                json!({"path": "a.txt", "content": "updated"}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
            "updated"
        );
    }

    #[tokio::test]
    async fn oversized_and_escaping_writes_are_rejected() {
        let dir = tempdir().unwrap();
        let error = WriteFileTool
            .execute(
                json!({"path": "../escape.txt", "content": "x"}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Filesystem(_)));

        let error = WriteFileTool
            .execute(
                json!({"path": "big.txt", "content": "x".repeat(MAX_WRITE_BYTES + 1)}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));
    }
}
