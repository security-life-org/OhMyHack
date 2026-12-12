//! `find_references`: word-boundary usages of a symbol across the workspace.
//!
//! Complements `search_symbols` (definitions) with usage sites. Same honesty
//! contract: heuristic line scanning, `.gitignore`-aware enumeration, bounded
//! output. Rejects patterns that are not plausible symbol names.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_workspace::{FileKind, ScanOptions, WorkspaceRoot, scan};
use serde_json::{Value, json};
use std::fmt::Write as _;

const MAX_MATCHES: usize = 100;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_SYMBOL_BYTES: usize = 128;

/// Finds word-boundary references to a symbol name.
#[derive(Debug, Default, Clone, Copy)]
pub struct FindReferencesTool;

fn is_symbol(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_SYMBOL_BYTES && {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && chars.all(|char| char.is_ascii_alphanumeric() || char == '_')
    }
}

#[async_trait]
impl Tool for FindReferencesTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "find_references",
            "Find word-boundary usages of a symbol name across text files. \
             Heuristic line scanning, not a compiler reference search; \
             metadata marks results as heuristic. Definition lines reported \
             by search_symbols are included when they match.",
            json!({
                "type": "object",
                "properties": {
                    "symbol": {"type": "string"},
                    "exclude": {"type": "string", "description": "Optional path prefix to exclude from results"},
                    "max_matches": {"type": "integer", "description": "Cap on returned usages (1..=100, default 50)"}
                },
                "required": ["symbol"],
                "additionalProperties": false
            }),
            ToolCategory::Search,
        )
        .requiring([PermissionKind::ReadFilesystem])
        .with_timeout_ms(30_000)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let symbol = input
            .get("symbol")
            .and_then(Value::as_str)
            .filter(|symbol| !symbol.is_empty())
            .ok_or_else(|| ToolError::InvalidInput("`symbol` must be a non-empty string".into()))?;
        if !is_symbol(symbol) {
            return Err(ToolError::InvalidInput(format!(
                "`symbol` `{symbol}` is not a plausible identifier"
            )));
        }
        let exclude = input
            .get("exclude")
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .map(|path| path.trim_matches('/').to_owned() + "/");
        let max_matches = input
            .get("max_matches")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(50)
            .clamp(1, MAX_MATCHES);

        let boundary = regex::escape(symbol);
        let matcher = regex::Regex::new(&format!(r"\b{boundary}\b")).map_err(|error| {
            ToolError::InvalidInput(format!("cannot build matcher for `{symbol}`: {error}"))
        })?;

        let root = WorkspaceRoot::open(context.workspace_root())?;
        let snapshot = scan(&root, &ScanOptions::default())?;
        let mut rendered = String::new();
        let mut matches = 0usize;
        let mut files_searched = 0usize;
        let mut truncated = false;

        'files: for file in snapshot.files.iter().filter(|file| {
            matches!(
                file.kind,
                FileKind::Source
                    | FileKind::Test
                    | FileKind::Configuration
                    | FileKind::Documentation
                    | FileKind::Manifest
            )
        }) {
            if let Some(exclude) = &exclude
                && file.path.starts_with(exclude.as_str())
            {
                continue;
            }
            if file.size > MAX_FILE_BYTES {
                continue;
            }
            let absolute = root.path().join(&file.path);
            let Ok(bytes) = std::fs::read(&absolute) else {
                continue;
            };
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            files_searched += 1;
            for (number, line) in text.lines().enumerate() {
                if !matcher.is_match(line) {
                    continue;
                }
                let trimmed: String = line.chars().take(240).collect();
                let _ = writeln!(rendered, "{}:{}: {}", file.path, number + 1, trimmed.trim());
                matches += 1;
                if matches >= max_matches {
                    truncated = true;
                    break 'files;
                }
            }
        }

        if matches == 0 {
            rendered.push_str("(no references)\n");
        }
        Ok(ToolOutput::text(rendered).with_metadata(json!({
            "symbol": symbol,
            "index": "heuristic",
            "matches": matches,
            "files_searched": files_searched,
            "truncated": truncated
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
            Arc::new(FileSystem::new(boundary, 64 * 1024)),
            CancellationToken::new(),
        )
    }

    #[tokio::test]
    async fn finds_word_boundary_usages_and_honors_exclusions() {
        let dir = tempdir().unwrap();
        std::fs::create_dir(dir.path().join("vendor")).unwrap();
        std::fs::write(
            dir.path().join("a.rs"),
            "fn authenticate() {}\nauthenticate();\nreauthenticate();\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("vendor/b.rs"), "authenticate();\n").unwrap();

        let output = FindReferencesTool
            .execute(json!({"symbol": "authenticate"}), context(dir.path()))
            .await
            .unwrap();
        assert!(output.as_text().contains("a.rs:1"), "{}", output.as_text());
        assert!(output.as_text().contains("a.rs:2"));
        assert!(!output.as_text().contains("reauthenticate"));

        let scoped = FindReferencesTool
            .execute(
                json!({"symbol": "authenticate", "exclude": "vendor"}),
                context(dir.path()),
            )
            .await
            .unwrap();
        assert!(!scoped.as_text().contains("vendor/b.rs"));
    }

    #[tokio::test]
    async fn non_identifiers_are_rejected() {
        let dir = tempdir().unwrap();
        let error = FindReferencesTool
            .execute(json!({"symbol": "not a symbol!"}), context(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(error, ToolError::InvalidInput(_)));
    }
}
