//! `search_symbols`: heuristic symbol definitions across the workspace.
//!
//! There is no Tree-sitter integration yet, so this tool uses per-language
//! definition patterns for Rust, Python, Go, JavaScript/TypeScript, Java, and
//! C-like files. Results are labeled `heuristic` in their metadata so callers
//! never mistake them for a parser-backed index.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_workspace::{ScanOptions, WorkspaceRoot, scan};
use regex::Regex;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::OnceLock;

const MAX_SYMBOLS: usize = 100;
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Finds function/type definitions by name pattern.
#[derive(Debug, Default, Clone, Copy)]
pub struct SearchSymbolsTool;

/// `(language hint, definition regex, kind)`. Order matters: first match wins.
fn definition_patterns() -> &'static [(Regex, &'static str)] {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            (r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)", "function"),
            (r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|type)\s+([A-Za-z_][A-Za-z0-9_]*)", "type"),
            (r"^\s*(?:const|static)\s+([A-Z_][A-Z0-9_]*)", "constant"),
            (r"^\s*(?:def|async\s+def)\s+([A-Za-z_][A-Za-z0-9_]*)", "function"),
            (r"^\s*class\s+([A-Za-z_][A-Za-z0-9_]*)", "class"),
            (r"^\s*func\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]*)", "function"),
            (r"^\s*(?:export\s+)?(?:async\s+)?function\s+([A-Za-z_$][A-Za-z0-9_$]*)", "function"),
            (r"^\s*(?:export\s+)?(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=", "variable"),
            (r"^\s*(?:export\s+)?(?:class|interface|type)\s+([A-Za-z_$][A-Za-z0-9_$]*)", "type"),
            (r"^\s*(?:public|private|protected|internal)\s+(?:static\s+)?(?:final\s+)?(?:class|interface|enum)\s+([A-Za-z_][A-Za-z0-9_]*)", "type"),
            (r"^\s*(?:inline\s+|static\s+)?[A-Za-z_][A-Za-z0-9_*\s]*\s+([A-Za-z_][A-Za-z0-9_]*)\s*\([^;]*\)\s*\{", "function"),
        ]
        .into_iter()
        .filter_map(|(pattern, kind)| Regex::new(pattern).ok().map(|regex| (regex, kind)))
        .collect()
    })
}

#[async_trait]
impl Tool for SearchSymbolsTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "search_symbols",
            "Find function, type, class, and constant definitions whose name \
             matches a pattern. Heuristic regex-based index (no parser); \
             metadata marks results as heuristic. Honors .gitignore and caps.",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "Regex matched against the symbol name (case-insensitive unless anchored)"},
                    "max_results": {"type": "integer", "description": "Cap on returned symbols (1..=100, default 50)"}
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
        let name = Regex::new(&format!("(?i)^(?:{pattern})$")).map_err(|error| {
            ToolError::InvalidInput(format!("invalid symbol pattern `{pattern}`: {error}"))
        })?;
        // Full-name match wins; otherwise fall back to a case-insensitive
        // substring test so `auth` still finds `authenticate`.
        let substring = pattern.to_ascii_lowercase();
        let max_results = input
            .get("max_results")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(50)
            .clamp(1, MAX_SYMBOLS);

        let root = WorkspaceRoot::open(context.workspace_root())?;
        let snapshot = scan(&root, &ScanOptions::default())?;
        let mut rendered = String::new();
        let mut found = 0usize;
        let mut truncated = false;

        'files: for file in snapshot.files.iter().filter(|file| {
            file.kind == ohmyhack_workspace::FileKind::Source
                || file.kind == ohmyhack_workspace::FileKind::Test
                || file.kind == ohmyhack_workspace::FileKind::Other
        }) {
            if file.size > MAX_FILE_BYTES {
                continue;
            }
            let path = root.path().join(&file.path);
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                for (regex, kind) in definition_patterns() {
                    let Some(captures) = regex.captures(line) else {
                        continue;
                    };
                    let Some(symbol) = captures.get(1) else {
                        continue;
                    };
                    if !(name.is_match(symbol.as_str())
                        || symbol.as_str().to_ascii_lowercase().contains(&substring))
                    {
                        break;
                    }
                    let _ = writeln!(
                        rendered,
                        "{}:{}: {} {}",
                        file.path,
                        number + 1,
                        kind,
                        symbol.as_str()
                    );
                    found += 1;
                    if found >= max_results {
                        truncated = true;
                        break 'files;
                    }
                    break;
                }
            }
        }

        if found == 0 {
            rendered.push_str("(no matching symbols)\n");
        }
        Ok(ToolOutput::text(rendered).with_metadata(json!({
            "pattern": pattern,
            "index": "heuristic",
            "symbols": found,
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
    async fn finds_rust_and_python_definitions() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("lib.rs"),
            "pub fn authenticate(username: &str) {}\nstruct Session {}\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("auth.py"),
            "def authenticate_user(name):\n    pass\nclass AuthManager:\n    pass\n",
        )
        .unwrap();

        let output = SearchSymbolsTool
            .execute(json!({"pattern": "auth"}), context(dir.path()))
            .await
            .unwrap();
        let text = output.as_text();
        assert!(text.contains("lib.rs:1: function authenticate"), "{text}");
        assert!(
            text.contains("auth.py:1: function authenticate_user"),
            "{text}"
        );
        assert!(text.contains("auth.py:3: class AuthManager"), "{text}");
        assert_eq!(output.metadata["index"], "heuristic");
        assert_eq!(output.metadata["symbols"], 3);
    }

    #[tokio::test]
    async fn unnamed_patterns_fall_back_to_substring_matching() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn parse_config() {}\n").unwrap();
        let output = SearchSymbolsTool
            .execute(json!({"pattern": "config"}), context(dir.path()))
            .await
            .unwrap();
        assert!(output.as_text().contains("parse_config"));
    }
}
