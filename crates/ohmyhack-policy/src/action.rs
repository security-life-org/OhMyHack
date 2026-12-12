//! Typed actions submitted to the policy engine.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the agent wants to do, independent of which tool implements it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCategory {
    ReadFile,
    WriteFile,
    EditFile,
    DeleteFile,
    ListDirectory,
    SearchFiles,
    ShellCommand,
    NetworkAccess,
    GitRead,
    GitCommit,
    GitPush,
    RunTests,
    InspectProject,
    McpCall,
}

impl ActionCategory {
    /// Stable lowercase label used in audit records.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::WriteFile => "write_file",
            Self::EditFile => "edit_file",
            Self::DeleteFile => "delete_file",
            Self::ListDirectory => "list_directory",
            Self::SearchFiles => "search_files",
            Self::ShellCommand => "shell_command",
            Self::NetworkAccess => "network_access",
            Self::GitRead => "git_read",
            Self::GitCommit => "git_commit",
            Self::GitPush => "git_push",
            Self::RunTests => "run_tests",
            Self::InspectProject => "inspect_project",
            Self::McpCall => "mcp_call",
        }
    }

    /// Read-only categories can run under the `read_only` policy mode.
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        matches!(
            self,
            Self::ReadFile
                | Self::ListDirectory
                | Self::SearchFiles
                | Self::GitRead
                | Self::InspectProject
        )
    }

    /// Categories that mutate files.
    #[must_use]
    pub const fn is_write(self) -> bool {
        matches!(self, Self::WriteFile | Self::EditFile | Self::DeleteFile)
    }
}

/// The concrete target of an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionTarget {
    Path { path: PathBuf },
    Command { program: String, args: Vec<String> },
    Url { url: String },
    None,
}

/// A complete action description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyAction {
    pub tool: String,
    pub category: ActionCategory,
    pub target: ActionTarget,
}

impl PolicyAction {
    /// Builds a filesystem action.
    #[must_use]
    pub fn path(
        tool: impl Into<String>,
        category: ActionCategory,
        path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            tool: tool.into(),
            category,
            target: ActionTarget::Path { path: path.into() },
        }
    }

    /// Builds a process action.
    #[must_use]
    pub fn command(tool: impl Into<String>, program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            tool: tool.into(),
            category: ActionCategory::ShellCommand,
            target: ActionTarget::Command {
                program: program.into(),
                args,
            },
        }
    }

    /// Builds a network action.
    #[must_use]
    pub fn network(tool: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            tool: tool.into(),
            category: ActionCategory::NetworkAccess,
            target: ActionTarget::Url { url: url.into() },
        }
    }

    /// Builds a category-only action.
    #[must_use]
    pub fn category(tool: impl Into<String>, category: ActionCategory) -> Self {
        Self {
            tool: tool.into(),
            category,
            target: ActionTarget::None,
        }
    }

    /// Returns the filesystem target, when present.
    #[must_use]
    pub fn path_target(&self) -> Option<&Path> {
        match &self.target {
            ActionTarget::Path { path } => Some(path),
            ActionTarget::Command { .. } | ActionTarget::Url { .. } | ActionTarget::None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_report_their_nature() {
        assert!(ActionCategory::ReadFile.is_read_only());
        assert!(!ActionCategory::ReadFile.is_write());
        assert!(ActionCategory::WriteFile.is_write());
        assert!(!ActionCategory::ShellCommand.is_read_only());
    }

    #[test]
    fn action_serializes_without_losing_target() {
        let action = PolicyAction::path("read_file", ActionCategory::ReadFile, "src/lib.rs");
        let json = serde_json::to_value(&action).unwrap();
        assert_eq!(json["target"]["kind"], "path");
        assert_eq!(json["target"]["path"], "src/lib.rs");
        assert_eq!(action.path_target(), Some(Path::new("src/lib.rs")));
    }
}
