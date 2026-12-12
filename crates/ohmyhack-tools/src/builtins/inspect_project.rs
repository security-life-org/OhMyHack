//! `inspect_project`: bounded repository summary.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, scan};
use serde_json::{Value, json};

/// Scans the workspace and returns a bounded, human-readable summary.
#[derive(Debug, Default, Clone, Copy)]
pub struct InspectProjectTool;

#[async_trait]
impl Tool for InspectProjectTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "inspect_project",
            "Inspect the workspace: languages, manifests, git branch, and a \
             bounded list of source files. Honors .gitignore and hard caps. \
             Does not read file contents.",
            json!({
                "type": "object",
                "properties": {
                    "max_files": {
                        "type": "integer",
                        "description": "Optional file cap (clamped to 1..=10000)"
                    }
                },
                "additionalProperties": false
            }),
            ToolCategory::Project,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(30_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let max_files = input
            .get("max_files")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(2_000)
            .clamp(1, 10_000);

        let root = WorkspaceRoot::open(context.workspace_root())?;
        let snapshot = scan(
            &root,
            &ScanOptions {
                max_files,
                ..ScanOptions::default()
            },
        )?;

        Ok(ToolOutput::text(snapshot.summary()).with_metadata(json!({
            "files": snapshot.files.len(),
            "directories": snapshot.directories,
            "truncated": snapshot.truncated,
            "git_repository": snapshot.git.is_repository,
            "language_count": snapshot.languages.len()
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::SessionId;
    use ohmyhack_executor::{FileSystem, WorkspaceBoundary};
    use std::path::Path;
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
    async fn summarizes_a_cargo_workspace() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn x() {}").unwrap();

        let output = InspectProjectTool
            .execute(json!({}), context(dir.path()))
            .await
            .unwrap();
        let text = output.as_text();
        assert!(text.contains("Repository:"));
        assert!(text.contains("Cargo.toml"));
        assert_eq!(output.metadata["files"], 2);
    }

    #[tokio::test]
    async fn max_files_is_clamped_and_reported() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "x").unwrap();
        std::fs::write(dir.path().join("b.rs"), "x").unwrap();
        let output = InspectProjectTool
            .execute(json!({"max_files": 1}), context(dir.path()))
            .await
            .unwrap();
        assert_eq!(output.metadata["files"], 1);
        assert_eq!(output.metadata["truncated"], true);
    }
}
