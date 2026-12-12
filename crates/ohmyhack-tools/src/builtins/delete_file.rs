//! `delete_file`: scoped file deletion inside the workspace.
//!
//! Only regular files can be removed. Symlinks and directories are refused by
//! the executor, and credential-like paths are denied by the policy engine
//! before this tool ever runs. Missing files are reported as success so
//! cleanup steps stay idempotent.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use serde_json::{Value, json};
use std::path::Path;

/// Deletes a workspace file.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeleteFileTool;

#[async_trait]
impl Tool for DeleteFileTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "delete_file",
            "Delete a regular file inside the workspace. Symlinks and \
             directories are refused. Missing files succeed with \
             existed=false. Requires explicit approval.",
            json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"],
                "additionalProperties": false
            }),
            ToolCategory::Filesystem,
        )
        .requiring([PermissionKind::DeleteFilesystem])
        .with_timeout_ms(10_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`path` must be a non-empty string".into()))?;
        let result = context.filesystem.delete_file(Path::new(path))?;
        let text = if result.existed {
            format!("deleted {}", result.path.display())
        } else {
            format!("no such file: {}", result.path.display())
        };
        Ok(ToolOutput::text(text).with_metadata(json!({
            "path": result.path.to_string_lossy(),
            "existed": result.existed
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
    async fn deletes_and_reports_missing() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x").unwrap();
        let output = DeleteFileTool
            .execute(json!({"path": "a.txt"}), context(dir.path()))
            .await
            .unwrap();
        assert_eq!(output.metadata["existed"], true);
        assert!(!dir.path().join("a.txt").exists());

        let output = DeleteFileTool
            .execute(json!({"path": "a.txt"}), context(dir.path()))
            .await
            .unwrap();
        assert_eq!(output.metadata["existed"], false);
    }

    #[tokio::test]
    async fn directories_and_traversal_are_rejected() {
        let dir = tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let error = DeleteFileTool
            .execute(json!({"path": "sub"}), context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Filesystem(_)));

        let error = DeleteFileTool
            .execute(json!({"path": "../escape.txt"}), context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::Filesystem(_)));
    }
}
