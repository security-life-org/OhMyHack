//! `list_directory`: bounded directory listing inside the workspace.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_executor::EntryKind;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::Path;

/// Lists workspace entries up to four levels deep.
#[derive(Debug, Default, Clone, Copy)]
pub struct ListDirectoryTool;

#[async_trait]
impl Tool for ListDirectoryTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "list_directory",
            "List files and directories inside the workspace. Symlinks are \
             reported but never followed. Depth is clamped to 1..=4.",
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Workspace-relative directory (default `.`)"
                    },
                    "depth": {
                        "type": "integer",
                        "description": "Recursion depth, 1..=4 (default 1)"
                    }
                },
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
            .unwrap_or(".");
        let depth = input
            .get("depth")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(1)
            .clamp(1, 4);

        let entries = context.filesystem.list_directory(Path::new(path), depth)?;

        let mut rendered = String::new();
        let mut directories = 0usize;
        let mut files = 0usize;
        for entry in &entries {
            let suffix = match entry.kind {
                EntryKind::Directory => {
                    directories += 1;
                    "/"
                }
                EntryKind::Symlink => "@ (symlink, not followed)",
                EntryKind::File => {
                    files += 1;
                    ""
                }
                EntryKind::Other => " (special)",
            };
            let size = entry
                .size
                .map(|size| format!(" ({size} bytes)"))
                .unwrap_or_default();
            let _ = writeln!(rendered, "{}{}{}", entry.path.display(), suffix, size);
        }

        if entries.is_empty() {
            rendered.push_str("(empty directory)\n");
        }

        Ok(ToolOutput::text(rendered).with_metadata(json!({
            "path": path,
            "depth": depth,
            "entries": entries.len(),
            "directories": directories,
            "files": files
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
    async fn lists_direct_children_by_default() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("README.md"), "hi").unwrap();
        let output = ListDirectoryTool
            .execute(json!({}), context(dir.path()))
            .await
            .unwrap();
        let text = output.as_text();
        assert!(text.contains("README.md"));
        assert!(text.contains("src/"));
        assert_eq!(output.metadata["depth"], 1);
    }

    #[tokio::test]
    async fn depth_is_clamped_to_four() {
        let dir = tempdir().unwrap();
        let output = ListDirectoryTool
            .execute(json!({"depth": 99}), context(dir.path()))
            .await
            .unwrap();
        assert_eq!(output.metadata["depth"], 4);
    }

    #[tokio::test]
    async fn symlinks_are_reported_not_followed() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("target.txt"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("target.txt", dir.path().join("link.txt")).unwrap();
        let output = ListDirectoryTool
            .execute(json!({}), context(dir.path()))
            .await
            .unwrap();
        #[cfg(unix)]
        assert!(output.as_text().contains("symlink"));
    }
}
