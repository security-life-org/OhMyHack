//! `read_file`: bounded, UTF-8 text reads inside the workspace.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::util::truncate_utf8;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::path::Path;

/// Reads a workspace file as text.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReadFileTool;

#[async_trait]
impl Tool for ReadFileTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "read_file",
            "Read a UTF-8 text file inside the workspace. Output is truncated at \
             the configured read cap. Binary files are rejected.",
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative path, e.g. src/main.rs"
                    },
                    "max_bytes": {
                        "type": "integer",
                        "description": "Optional lower cap for this read"
                    }
                },
                "required": ["path"],
                "additionalProperties": false
            }),
            ToolCategory::Filesystem,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(10_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`path` must be a non-empty string".into()))?;
        let requested_cap = input
            .get("max_bytes")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .filter(|value| *value > 0);

        let result = context.filesystem.read_text(Path::new(path))?;
        let mut content = result.content;
        let mut truncated = result.truncated;
        if let Some(cap) = requested_cap
            && content.len() > cap
        {
            let (slice, cut) = truncate_utf8(&content, cap);
            content = slice.to_owned();
            truncated |= cut;
        }

        Ok(ToolOutput::text(content).with_metadata(json!({
            "path": result.path.to_string_lossy(),
            "bytes_read": result.bytes_read,
            "total_bytes": result.total_bytes,
            "truncated": truncated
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

    fn context(root: &Path, max_read: usize) -> ToolContext {
        let boundary = WorkspaceBoundary::new(root).unwrap();
        ToolContext::new(
            SessionId::from("ses-test"),
            Arc::new(FileSystem::new(boundary, max_read)),
            CancellationToken::new(),
        )
    }

    #[tokio::test]
    async fn reads_text() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("hello.txt"), "hello\n").unwrap();
        let output = ReadFileTool
            .execute(json!({"path": "hello.txt"}), context(dir.path(), 1024))
            .await
            .unwrap();
        assert_eq!(output.as_text(), "hello\n");
        assert_eq!(output.metadata["truncated"], false);
    }

    #[tokio::test]
    async fn per_call_cap_truncates() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("big.txt"), "abcdefghij").unwrap();
        let output = ReadFileTool
            .execute(
                json!({"path": "big.txt", "max_bytes": 4}),
                context(dir.path(), 1024),
            )
            .await
            .unwrap();
        assert_eq!(output.as_text(), "abcd");
        assert_eq!(output.metadata["truncated"], true);
    }

    #[tokio::test]
    async fn missing_path_argument_is_rejected() {
        let dir = tempdir().unwrap();
        let error = ReadFileTool
            .execute(json!({}), context(dir.path(), 1024))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn traversal_is_rejected_by_executor() {
        let dir = tempdir().unwrap();
        let error = ReadFileTool
            .execute(json!({"path": "../etc/passwd"}), context(dir.path(), 1024))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Filesystem(_)));
    }

    #[test]
    fn definition_requires_filesystem_read() {
        let definition = ReadFileTool.definition();
        assert_eq!(definition.category, ToolCategory::Filesystem);
        assert_eq!(definition.permissions, vec![PermissionKind::ReadFilesystem]);
    }
}
