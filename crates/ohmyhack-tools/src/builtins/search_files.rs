//! `search_files`: bounded content search with `.gitignore` support.
//!
//! Uses the workspace scanner to enumerate files (so ignore rules and caps
//! apply), then scans file contents line by line. Binary or oversized files
//! are skipped and reported, never loaded fully into memory.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, scan};
use serde_json::{Value, json};
use std::fmt::Write as _;

const MAX_MATCHES: usize = 100;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_LINE_BYTES: usize = 4_096;

/// Searches workspace file contents with a regex or literal pattern.
#[derive(Debug, Default, Clone, Copy)]
pub struct SearchFilesTool;

#[async_trait]
impl Tool for SearchFilesTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "search_files",
            "Search workspace file contents line by line. Honors .gitignore \
             and hard caps. `pattern` is a Rust regex unless `literal` is \
             true. Returns matches with file, line, and truncated text.",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "literal": {"type": "boolean", "description": "Match plain text instead of regex (default false)"},
                    "path": {"type": "string", "description": "Optional subtree to restrict the search"},
                    "max_matches": {"type": "integer", "description": "Cap on returned matches (1..=100, default 50)"}
                },
                "required": ["pattern"],
                "additionalProperties": false
            }),
            ToolCategory::Search,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(30_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let pattern = input
            .get("pattern")
            .and_then(Value::as_str)
            .filter(|pattern| !pattern.is_empty())
            .ok_or_else(|| {
                ToolError::InvalidInput("`pattern` must be a non-empty string".into())
            })?;
        let literal = input
            .get("literal")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let max_matches = input
            .get("max_matches")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(50)
            .clamp(1, MAX_MATCHES);
        let subtree = input
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty());

        let matcher: Matcher = if literal {
            Matcher::Literal(pattern.to_owned())
        } else {
            let regex = regex::Regex::new(pattern).map_err(|error| {
                ToolError::InvalidInput(format!("invalid regex `{pattern}`: {error}"))
            })?;
            Matcher::Regex(regex)
        };

        let root = WorkspaceRoot::open(context.workspace_root())?;
        let snapshot = scan(&root, &ScanOptions::default())?;
        let prefix = subtree.map(|path| path.trim_matches('/').to_owned() + "/");

        let mut rendered = String::new();
        let mut matches = 0usize;
        let mut files_searched = 0usize;
        let mut files_skipped = 0usize;
        let mut truncated = false;

        'files: for file in snapshot.files.iter().filter(|file| file.kind.is_texty()) {
            if let Some(prefix) = &prefix
                && !file.path.starts_with(prefix.as_str())
                && Some(file.path.as_str()) != subtree
            {
                continue;
            }
            if file.size > MAX_FILE_BYTES {
                files_skipped += 1;
                continue;
            }
            let absolute = root.path().join(&file.path);
            let Ok(bytes) = std::fs::read(&absolute) else {
                files_skipped += 1;
                continue;
            };
            if bytes.contains(&0) {
                files_skipped += 1;
                continue;
            }
            files_searched += 1;
            let Ok(text) = std::str::from_utf8(&bytes) else {
                files_skipped += 1;
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                let trimmed: String = line.chars().take(MAX_LINE_BYTES).collect();
                let spanned = if trimmed.len() < line.len() {
                    format!("{trimmed}…")
                } else {
                    trimmed
                };
                if matcher.is_match(&spanned) {
                    let _ = writeln!(rendered, "{}:{}: {}", file.path, number + 1, spanned.trim());
                    matches += 1;
                    if matches >= max_matches {
                        truncated = true;
                        break 'files;
                    }
                }
                if context.cancel.is_cancelled() {
                    return Err(ToolError::Cancelled {
                        tool: "search_files".into(),
                    });
                }
            }
        }

        if matches == 0 {
            rendered.push_str("(no matches)\n");
        }
        if let Some(subtree) = subtree {
            let _ = writeln!(rendered, "scope: {subtree}");
        }

        Ok(ToolOutput::text(rendered).with_metadata(json!({
            "pattern": pattern,
            "literal": literal,
            "matches": matches,
            "files_searched": files_searched,
            "files_skipped": files_skipped,
            "truncated": truncated
        })))
    }
}

enum Matcher {
    Literal(String),
    Regex(regex::Regex),
}

impl Matcher {
    fn is_match(&self, line: &str) -> bool {
        match self {
            Self::Literal(needle) => line.contains(needle),
            Self::Regex(regex) => regex.is_match(line),
        }
    }
}

/// Text-bearing files in this scan entry set.
trait Texty {
    fn is_texty(&self) -> bool;
}

impl Texty for ohmyhack_workspace::FileKind {
    fn is_texty(&self) -> bool {
        matches!(
            self,
            ohmyhack_workspace::FileKind::Source
                | ohmyhack_workspace::FileKind::Test
                | ohmyhack_workspace::FileKind::Configuration
                | ohmyhack_workspace::FileKind::Documentation
                | ohmyhack_workspace::FileKind::Manifest
        )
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
            Arc::new(FileSystem::new(boundary, 64 * 1024)),
            CancellationToken::new(),
        )
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("main.rs"), "fn main() {\n    todo!();\n}\n").unwrap();
        std::fs::write(dir.path().join("README.md"), "TODO: document\n").unwrap();
        std::fs::write(dir.path().join("ignored.txt"), "todo\n").unwrap();
        std::fs::write(dir.path().join(".gitignore"), "ignored.txt\n").unwrap();
        dir
    }

    #[tokio::test]
    async fn finds_regex_and_literal_matches() {
        let dir = fixture();
        let output = SearchFilesTool
            .execute(json!({"pattern": "todo!\\(\\)"}), context(dir.path()))
            .await
            .unwrap();
        assert!(
            output.as_text().contains("main.rs:2"),
            "{}",
            output.as_text()
        );
        assert_eq!(output.metadata["files_skipped"], 0);

        let output = SearchFilesTool
            .execute(
                json!({"pattern": "TODO", "literal": true}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert!(output.as_text().contains("README.md:1"));
        assert!(!output.as_text().contains("ignored.txt"));
    }

    #[tokio::test]
    async fn invalid_regex_is_rejected_before_any_search() {
        let dir = fixture();
        let error = SearchFilesTool
            .execute(json!({"pattern": "(unclosed"}), context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn matches_are_capped() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x\n".repeat(200).trim_end()).unwrap();
        // Give the file a searchable extension so it counts as text.
        std::fs::rename(dir.path().join("a.txt"), dir.path().join("a.md")).unwrap();
        let output = SearchFilesTool
            .execute(
                json!({"pattern": "x", "max_matches": 5}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert_eq!(output.metadata["matches"], 5);
        assert_eq!(output.metadata["truncated"], true);
    }
}
