//! `edit_file`: exact-fragment replacement inside the workspace.
//!
//! The match must be unique: zero or multiple occurrences are rejected so a
//! model cannot silently rewrite the wrong region. Authorization stays with the
//! policy engine.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::path::Path;

/// Replaces one exact text fragment in a workspace file.
#[derive(Debug, Default, Clone, Copy)]
pub struct EditFileTool;

#[async_trait]
impl Tool for EditFileTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "edit_file",
            "Replace one exact text fragment in a workspace file. `old_text` \
             must occur exactly once; the replacement must stay under the 1 \
             MiB file cap. Requires approval under the default policy.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "old_text": {"type": "string"},
                    "new_text": {"type": "string"}
                },
                "required": ["path", "old_text", "new_text"],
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
        let old_text = input
            .get("old_text")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`old_text` must be non-empty".into()))?;
        let new_text = input
            .get("new_text")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::InvalidInput("`new_text` must be a string".into()))?;

        let read = context.filesystem.read_text(Path::new(path))?;
        let occurrences = read.content.matches(old_text).count();
        if occurrences == 0 {
            return Err(ToolError::InvalidInput(format!(
                "`old_text` was not found in {}",
                read.path.display()
            )));
        }
        if occurrences > 1 {
            return Err(ToolError::InvalidInput(format!(
                "`old_text` occurs {occurrences} times in {}; narrow the fragment",
                read.path.display()
            )));
        }
        let updated = read.content.replacen(old_text, new_text, 1);
        let result = context
            .filesystem
            .write_atomic(Path::new(path), updated.as_bytes())?;
        Ok(ToolOutput::text(format!(
            "edited {} ({} bytes)",
            result.path.display(),
            result.bytes_written
        ))
        .with_metadata(json!({
            "path": result.path.to_string_lossy(),
            "bytes_written": result.bytes_written,
            "old_bytes": old_text.len(),
            "new_bytes": new_text.len()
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
    async fn replaces_exact_fragment() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello world").unwrap();
        EditFileTool
            .execute(
                json!({"path": "a.txt", "old_text": "world", "new_text": "rust"}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
            "hello rust"
        );
    }

    #[tokio::test]
    async fn missing_and_ambiguous_fragments_are_rejected() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "aaa").unwrap();
        let error = EditFileTool
            .execute(
                json!({"path": "a.txt", "old_text": "missing", "new_text": "x"}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));

        let error = EditFileTool
            .execute(
                json!({"path": "a.txt", "old_text": "a", "new_text": "x"}),
                context(dir.path()),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(error, ToolError::InvalidInput(_)),
            "ambiguous match must be rejected"
        );
    }
}
