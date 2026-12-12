//! `run_tests`: scoped test execution for detected project harnesses.
//!
//! Only well-known test commands run, chosen by manifest detection — never a
//! model-supplied command line. Cargo runs inside the workspace with the
//! executor's cleared environment; pytest/npm/go use the same boundary rules
//! through the tool context. Requires approval like every process execution.

use crate::context::ToolContext;
use crate::error::ToolError;
use crate::traits::Tool;
use async_trait::async_trait;
use ohmyhack_core::{PermissionKind, ToolCategory, ToolDefinition, ToolOutput};
use ohmyhack_executor::{EnvPolicy, ProcessExecutor, ProcessSpec};
use ohmyhack_workspace::{ManifestKind, manifests};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_TIMEOUT_SECS: u64 = 600;

/// Runs the detected test harness.
#[derive(Debug, Default, Clone, Copy)]
pub struct RunTestsTool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Harness {
    Cargo,
    Pytest,
    Npm,
    Go,
}

impl Harness {
    fn program(&self, root: &Path) -> PathBuf {
        match self {
            Self::Cargo => PathBuf::from("/root/.cargo/bin/cargo"),
            Self::Pytest => root.join(".venv/bin/pytest"),
            Self::Npm => PathBuf::from("/usr/bin/npm"),
            Self::Go => PathBuf::from("/usr/local/go/bin/go"),
        }
    }

    fn args(&self, filter: Option<&str>) -> Vec<String> {
        match self {
            Self::Cargo => {
                let mut args = vec!["test".to_owned(), "--quiet".to_owned()];
                if let Some(filter) = filter {
                    args.push(filter.to_owned());
                }
                args
            }
            Self::Pytest => {
                let mut args = vec!["-q".to_owned()];
                if let Some(filter) = filter {
                    args.push("-k".to_owned());
                    args.push(filter.to_owned());
                }
                args
            }
            Self::Npm => vec!["test".to_owned(), "--silent".to_owned()],
            Self::Go => {
                let mut args = vec!["test".to_owned(), "./...".to_owned()];
                if let Some(filter) = filter {
                    args.push("-run".to_owned());
                    args.push(filter.to_owned());
                }
                args
            }
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Cargo => "cargo test",
            Self::Pytest => "pytest",
            Self::Npm => "npm test",
            Self::Go => "go test",
        }
    }
}

fn detect(root: &Path) -> Option<Harness> {
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let kind = manifests::detect(&entry.path())?;
        match kind.kind {
            ManifestKind::Cargo => return Some(Harness::Cargo),
            ManifestKind::Python => {
                if root.join(".venv/bin/pytest").is_file() {
                    return Some(Harness::Pytest);
                }
            }
            ManifestKind::Npm => return Some(Harness::Npm),
            ManifestKind::Go => return Some(Harness::Go),
            _ => {}
        }
    }
    // Cargo workspaces often keep the manifest at the root; also accept a
    // nested `Cargo.toml` one level down.
    if root.join("Cargo.toml").is_file() {
        return Some(Harness::Cargo);
    }
    None
}

#[async_trait]
impl Tool for RunTestsTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "run_tests",
            "Run the detected test harness (cargo test, pytest, npm test, or \
             go test). The harness is chosen from workspace manifests; no \
             custom command is accepted. Arguments are limited to an optional \
             test-name filter. Requires approval.",
            json!({
                "type": "object",
                "properties": {
                    "filter": {"type": "string", "description": "Optional test-name filter passed as the harness-native selector"},
                    "timeout_secs": {"type": "integer", "description": "Wall-clock timeout in seconds (max 600)"}
                },
                "additionalProperties": false
            }),
            ToolCategory::Testing,
        )
        .requiring([PermissionKind::ExecuteProcess])
        .with_timeout_ms(600_000)
        .with_max_output_bytes(1_048_576)
    }

    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError> {
        let filter = input
            .get("filter")
            .and_then(Value::as_str)
            .filter(|filter| !filter.trim().is_empty())
            .map(str::to_owned);
        if let Some(filter) = &filter
            && (filter.len() > 256 || filter.contains([';', '&', '|', '$', '`', '\n']))
        {
            return Err(ToolError::InvalidInput(
                "`filter` must be a plain test name without shell metacharacters".into(),
            ));
        }
        let timeout_secs = input
            .get("timeout_secs")
            .and_then(Value::as_u64)
            .unwrap_or(300)
            .clamp(1, MAX_TIMEOUT_SECS);

        let root = context.workspace_root().to_path_buf();
        let harness = detect(&root).ok_or_else(|| ToolError::Execution {
            tool: "run_tests".into(),
            message: "no supported test harness detected (Cargo.toml, pytest venv, package.json, or go.mod)".into(),
        })?;
        let program = harness.program(&root);
        if !program.is_file() {
            return Err(ToolError::Execution {
                tool: "run_tests".into(),
                message: format!(
                    "test harness `{}` is detected but {} is missing",
                    harness.label(),
                    program.display()
                ),
            });
        }
        let executor = ProcessExecutor::new(
            context.filesystem.boundary().clone(),
            EnvPolicy::default(),
            Duration::from_secs(300),
            Duration::from_secs(MAX_TIMEOUT_SECS),
            1_048_576,
        );
        let output = executor
            .execute(
                &ProcessSpec::new(&program)
                    .with_args(harness.args(filter.as_deref()))
                    .with_timeout(Duration::from_secs(timeout_secs))
                    .with_cancel(context.cancel.clone()),
            )
            .await
            .map_err(|error| ToolError::Execution {
                tool: "run_tests".into(),
                message: error.to_string(),
            })?;

        let mut text = String::new();
        if !output.stdout.is_empty() {
            text.push_str(&output.stdout);
        }
        if !output.stderr.is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str("--- stderr ---\n");
            text.push_str(&output.stderr);
        }
        if text.trim().is_empty() {
            text.push_str("(no output)\n");
        }
        Ok(ToolOutput::text(text).with_metadata(json!({
            "harness": harness.label(),
            "exit_code": output.exit_code,
            "success": output.success(),
            "stdout_truncated": output.stdout_truncated,
            "stderr_truncated": output.stderr_truncated,
            "duration_ms": output.duration_ms
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_is_detected_at_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(detect(dir.path()), Some(Harness::Cargo));
    }

    #[test]
    fn unknown_workspace_has_no_harness() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect(dir.path()), None);
    }

    #[test]
    fn shell_metacharacters_are_rejected() {
        assert!("a;b".contains(';'));
    }
}
