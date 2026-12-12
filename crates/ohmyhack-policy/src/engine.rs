//! Deterministic policy evaluation.
//!
//! Evaluation order is fixed:
//! 1. validate the action target shape,
//! 2. resolve and contain filesystem paths,
//! 3. deny credential-like paths,
//! 4. apply the configured mode and approval matrix.
//!
//! The engine performs no async work and never consults the model. Filesystem
//! metadata is read only to defeat symlink escapes; a denial is returned before
//! any tool runs.

use crate::action::{ActionCategory, ActionTarget, PolicyAction};
use crate::decision::PolicyDecision;
use crate::error::PolicyError;
use ohmyhack_core::config::{PolicyMode, SecurityConfig};
use std::path::{Component, Path, PathBuf};

/// Names that always indicate credential material.
const SENSITIVE_NAMES: &[&str] = &[
    ".env",
    ".git-credentials",
    ".netrc",
    ".npmrc",
    ".pgpass",
    ".pypirc",
    "credentials",
    "credentials.json",
    "id_ecdsa",
    "id_ed25519",
    "id_rsa",
];

/// Directory names that hold credentials or private keys.
const SENSITIVE_DIRS: &[&str] = &[
    ".aws",
    ".azure",
    ".docker",
    ".gcloud",
    ".gnupg",
    ".kube",
    ".password-store",
    ".ssh",
];

/// File extensions that commonly hold private key material.
const SENSITIVE_EXTENSIONS: &[&str] =
    &["jks", "kdbx", "key", "keystore", "p12", "pem", "pfx", "ppk"];

/// Policy engine bound to one canonical workspace root.
#[derive(Debug)]
pub struct PolicyEngine {
    security: SecurityConfig,
    root: PathBuf,
}

impl PolicyEngine {
    /// Creates an engine for an existing workspace directory.
    pub fn new(
        security: &SecurityConfig,
        workspace: impl AsRef<Path>,
    ) -> Result<Self, PolicyError> {
        let workspace = workspace.as_ref();
        if !workspace.exists() {
            return Err(PolicyError::WorkspaceMissing(workspace.to_path_buf()));
        }
        if !workspace.is_dir() {
            return Err(PolicyError::WorkspaceNotDirectory(workspace.to_path_buf()));
        }
        let root = workspace
            .canonicalize()
            .map_err(|source| PolicyError::WorkspaceAccess {
                path: workspace.to_path_buf(),
                source,
            })?;
        Ok(Self {
            security: security.clone(),
            root,
        })
    }

    /// Canonical workspace root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Configured policy mode.
    #[must_use]
    pub fn mode(&self) -> PolicyMode {
        self.security.default_policy
    }

    /// Security configuration in effect.
    #[must_use]
    pub fn security(&self) -> &SecurityConfig {
        &self.security
    }

    /// Evaluates one action.
    #[must_use]
    pub fn evaluate(&self, action: &PolicyAction) -> PolicyDecision {
        if let Err(decision) = self.validate_target_shape(action) {
            return decision;
        }

        let outside = match action.path_target() {
            Some(path) => match self.check_path(path, action.category.is_write()) {
                Ok(outside) => outside,
                Err(decision) => return decision,
            },
            None => false,
        };

        let mode = self.security.default_policy;
        if mode == PolicyMode::ReadOnly && !action.category.is_read_only() {
            return PolicyDecision::deny(format!(
                "read-only policy denies {} (tool `{}`)",
                action.category.as_str(),
                action.tool
            ));
        }

        match action.category {
            ActionCategory::ReadFile
            | ActionCategory::ListDirectory
            | ActionCategory::SearchFiles
            | ActionCategory::GitRead
            | ActionCategory::InspectProject => {
                if outside {
                    PolicyDecision::require_approval(format!(
                        "`{}` targets a path outside the workspace",
                        action.tool
                    ))
                } else {
                    PolicyDecision::Allow
                }
            }
            ActionCategory::WriteFile | ActionCategory::EditFile | ActionCategory::DeleteFile => {
                let needs_approval = outside
                    || self.security.require_approval_for_writes
                    || mode == PolicyMode::Interactive;
                if needs_approval {
                    PolicyDecision::require_approval(format!(
                        "{} modifies `{}`",
                        action.category.as_str(),
                        action
                            .path_target()
                            .map(|path| path.display().to_string())
                            .unwrap_or_default()
                    ))
                } else {
                    PolicyDecision::Allow
                }
            }
            ActionCategory::ShellCommand => {
                let needs_approval =
                    self.security.require_approval_for_shell || mode == PolicyMode::Interactive;
                if needs_approval {
                    PolicyDecision::require_approval(format!(
                        "tool `{}` requests process execution",
                        action.tool
                    ))
                } else {
                    PolicyDecision::Allow
                }
            }
            ActionCategory::NetworkAccess => self.evaluate_network(action),
            ActionCategory::GitCommit | ActionCategory::GitPush => {
                let needs_approval =
                    self.security.require_approval_for_writes || mode == PolicyMode::Interactive;
                if needs_approval {
                    PolicyDecision::require_approval(format!(
                        "`{}` changes git history/remotes",
                        action.category.as_str()
                    ))
                } else {
                    PolicyDecision::Allow
                }
            }
            ActionCategory::RunTests => {
                let needs_approval =
                    self.security.require_approval_for_tests || mode == PolicyMode::Interactive;
                if needs_approval {
                    PolicyDecision::require_approval("running tests executes project code")
                } else {
                    PolicyDecision::Allow
                }
            }
            ActionCategory::McpCall => {
                if mode == PolicyMode::AutoApprove {
                    PolicyDecision::Allow
                } else {
                    PolicyDecision::require_approval(format!(
                        "MCP tool `{}` is an external trust boundary",
                        action.tool
                    ))
                }
            }
        }
    }

    fn evaluate_network(&self, action: &PolicyAction) -> PolicyDecision {
        if !self.security.allow_network {
            return PolicyDecision::deny("network access is disabled by configuration");
        }
        if self.security.default_policy == PolicyMode::AutoApprove {
            PolicyDecision::Allow
        } else {
            PolicyDecision::require_approval(format!(
                "tool `{}` requests network access",
                action.tool
            ))
        }
    }

    fn validate_target_shape(&self, action: &PolicyAction) -> Result<(), PolicyDecision> {
        match (&action.target, action.category) {
            (
                ActionTarget::None,
                ActionCategory::ReadFile
                | ActionCategory::WriteFile
                | ActionCategory::EditFile
                | ActionCategory::DeleteFile
                | ActionCategory::ListDirectory
                | ActionCategory::SearchFiles
                | ActionCategory::GitRead,
            ) => Err(PolicyDecision::deny(format!(
                "tool `{}` requires a filesystem path target",
                action.tool
            ))),
            (ActionTarget::Command { program, .. }, ActionCategory::ShellCommand) => {
                if program.trim().is_empty() {
                    return Err(PolicyDecision::deny("empty executable path"));
                }
                if !Path::new(program).is_absolute() {
                    return Err(PolicyDecision::deny(
                        "executable path must be absolute; PATH lookup is not permitted",
                    ));
                }
                Ok(())
            }
            (ActionTarget::Url { url }, ActionCategory::NetworkAccess) => {
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err(PolicyDecision::deny(
                        "network target must be an http(s) URL",
                    ));
                }
                Ok(())
            }
            (ActionTarget::None, ActionCategory::ShellCommand) => Err(PolicyDecision::deny(
                "shell command requires executable and argument array",
            )),
            (ActionTarget::None, ActionCategory::NetworkAccess) => {
                Err(PolicyDecision::deny("network action requires a URL target"))
            }
            _ => Ok(()),
        }
    }

    /// Returns `Ok(true)` when the path is outside the workspace but external
    /// access is explicitly permitted (the caller must then require approval).
    fn check_path(&self, path: &Path, write: bool) -> Result<bool, PolicyDecision> {
        if path.as_os_str().is_empty() {
            return Err(PolicyDecision::deny("empty path"));
        }
        if is_sensitive_path(path) {
            return Err(PolicyDecision::deny(format!(
                "credential-like path is always denied: {}",
                path.display()
            )));
        }

        let candidate = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        let normalized = normalize_lexical(&candidate);
        let mut outside = !normalized.starts_with(&self.root);

        if std::fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.file_type().is_symlink())
            && write
        {
            return Err(PolicyDecision::deny(format!(
                "refusing to write through symlink: {}",
                path.display()
            )));
        }

        let anchor = if candidate.exists() {
            candidate.canonicalize().ok()
        } else {
            nearest_existing_ancestor(&candidate).and_then(|ancestor| ancestor.canonicalize().ok())
        };

        if let Some(anchor) = anchor {
            if !anchor.starts_with(&self.root) {
                outside = true;
            }
            if is_sensitive_path(&anchor) {
                return Err(PolicyDecision::deny(format!(
                    "path resolves to credential-like location: {}",
                    anchor.display()
                )));
            }
        }

        if outside {
            if self.security.workspace_only || !self.security.allow_external_filesystem {
                return Err(PolicyDecision::deny(format!(
                    "path escapes workspace boundary: {}",
                    path.display()
                )));
            }
            return Ok(true);
        }
        Ok(false)
    }
}

fn nearest_existing_ancestor(path: &Path) -> Option<&Path> {
    let mut current = path;
    loop {
        if current.exists() {
            return Some(current);
        }
        current = current.parent()?;
    }
}

/// Lexically normalizes `.` and `..` components without touching the filesystem.
fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Returns whether any component of `path` looks like credential material.
///
/// This is a public, side-effect-free helper so the CLI (`security audit`) can
/// report the same classification the policy engine enforces.
#[must_use]
pub fn is_sensitive_path(path: &Path) -> bool {
    for component in path.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        let name = name.to_string_lossy().to_ascii_lowercase();
        if SENSITIVE_NAMES.contains(&name.as_str()) || SENSITIVE_DIRS.contains(&name.as_str()) {
            return true;
        }
        if name.starts_with(".env.") {
            return true;
        }
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .is_some_and(|extension| SENSITIVE_EXTENSIONS.contains(&extension.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ohmyhack_core::config::SecurityConfig;
    use tempfile::tempdir;

    fn engine(root: &Path) -> PolicyEngine {
        PolicyEngine::new(&SecurityConfig::default(), root).unwrap()
    }

    fn write_action(path: &str) -> PolicyAction {
        PolicyAction::path("write_file", ActionCategory::WriteFile, path)
    }

    #[test]
    fn read_inside_workspace_is_allowed() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "fn main() {}").unwrap();
        let engine = engine(dir.path());

        let decision = engine.evaluate(&PolicyAction::path(
            "read_file",
            ActionCategory::ReadFile,
            "src/lib.rs",
        ));
        assert!(decision.is_allowed(), "{decision:?}");
    }

    #[test]
    fn writes_require_approval_by_default() {
        let dir = tempdir().unwrap();
        let decision = engine(dir.path()).evaluate(&write_action("src/new.rs"));
        assert!(decision.requires_approval(), "{decision:?}");
    }

    #[test]
    fn read_only_mode_denies_writes_and_shell() {
        let dir = tempdir().unwrap();
        let security = SecurityConfig {
            default_policy: PolicyMode::ReadOnly,
            ..SecurityConfig::default()
        };
        let engine = PolicyEngine::new(&security, dir.path()).unwrap();

        assert!(engine.evaluate(&write_action("a.txt")).is_denied());
        assert!(
            engine
                .evaluate(&PolicyAction::command("shell", "/usr/bin/true", vec![]))
                .is_denied()
        );
        assert!(
            engine
                .evaluate(&PolicyAction::path(
                    "read_file",
                    ActionCategory::ReadFile,
                    "a.txt"
                ))
                .is_allowed()
        );
    }

    #[test]
    fn auto_approve_allows_writes_when_configured() {
        let dir = tempdir().unwrap();
        let security = SecurityConfig {
            default_policy: PolicyMode::AutoApprove,
            require_approval_for_writes: false,
            ..SecurityConfig::default()
        };
        let engine = PolicyEngine::new(&security, dir.path()).unwrap();
        assert!(engine.evaluate(&write_action("a.txt")).is_allowed());
    }

    #[test]
    fn traversal_is_denied() {
        let dir = tempdir().unwrap();
        let decision = engine(dir.path()).evaluate(&PolicyAction::path(
            "read_file",
            ActionCategory::ReadFile,
            "../outside.txt",
        ));
        assert!(decision.is_denied(), "{decision:?}");
    }

    #[test]
    fn absolute_path_outside_is_denied() {
        let dir = tempdir().unwrap();
        let decision = engine(dir.path()).evaluate(&PolicyAction::path(
            "read_file",
            ActionCategory::ReadFile,
            "/etc/passwd",
        ));
        assert!(decision.is_denied(), "{decision:?}");
    }

    #[test]
    fn absolute_path_inside_is_allowed() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "a").unwrap();
        let engine = engine(dir.path());
        let decision = engine.evaluate(&PolicyAction::path(
            "read_file",
            ActionCategory::ReadFile,
            dir.path().join("a.txt"),
        ));
        assert!(decision.is_allowed(), "{decision:?}");
    }

    #[test]
    fn credential_paths_are_denied() {
        let dir = tempdir().unwrap();
        let engine = engine(dir.path());
        for path in [".env", "secrets/id_rsa", ".ssh/config", "certs/server.pem"] {
            let decision = engine.evaluate(&PolicyAction::path(
                "read_file",
                ActionCategory::ReadFile,
                path,
            ));
            assert!(
                decision.is_denied(),
                "expected deny for {path}: {decision:?}"
            );
        }
    }

    #[test]
    fn shell_requires_absolute_program_and_approval() {
        let dir = tempdir().unwrap();
        let engine = engine(dir.path());

        let relative = engine.evaluate(&PolicyAction::command("shell", "true", vec![]));
        assert!(relative.is_denied(), "{relative:?}");

        let absolute = engine.evaluate(&PolicyAction::command("shell", "/usr/bin/true", vec![]));
        assert!(absolute.requires_approval(), "{absolute:?}");
    }

    #[test]
    fn network_is_denied_by_default_and_requires_approval_when_enabled() {
        let dir = tempdir().unwrap();
        let default_engine = engine(dir.path());
        assert!(
            default_engine
                .evaluate(&PolicyAction::network("fetch", "https://example.com"))
                .is_denied()
        );

        let security = SecurityConfig {
            allow_network: true,
            ..SecurityConfig::default()
        };
        let enabled = PolicyEngine::new(&security, dir.path()).unwrap();
        assert!(
            enabled
                .evaluate(&PolicyAction::network("fetch", "https://example.com"))
                .requires_approval()
        );
    }

    #[test]
    fn tests_and_git_require_approval() {
        let dir = tempdir().unwrap();
        let engine = engine(dir.path());
        assert!(
            engine
                .evaluate(&PolicyAction::category(
                    "run_tests",
                    ActionCategory::RunTests
                ))
                .requires_approval()
        );
        assert!(
            engine
                .evaluate(&PolicyAction::category(
                    "git_commit",
                    ActionCategory::GitCommit
                ))
                .requires_approval()
        );
        assert!(
            engine
                .evaluate(&PolicyAction::category("git_push", ActionCategory::GitPush))
                .requires_approval()
        );
    }

    #[test]
    fn external_paths_require_explicit_configuration() {
        let dir = tempdir().unwrap();
        let workspace = dir.path().join("ws");
        std::fs::create_dir(&workspace).unwrap();
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "secret").unwrap();

        let default_engine = engine(&workspace);
        assert!(
            default_engine
                .evaluate(&PolicyAction::path(
                    "read_file",
                    ActionCategory::ReadFile,
                    &outside
                ))
                .is_denied()
        );

        let security = SecurityConfig {
            workspace_only: false,
            allow_external_filesystem: true,
            ..SecurityConfig::default()
        };
        let permissive = PolicyEngine::new(&security, &workspace).unwrap();
        assert!(
            permissive
                .evaluate(&PolicyAction::path(
                    "read_file",
                    ActionCategory::ReadFile,
                    &outside
                ))
                .requires_approval()
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_denied() {
        let dir = tempdir().unwrap();
        let workspace = dir.path().join("ws");
        std::fs::create_dir(&workspace).unwrap();
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "secret").unwrap();
        std::os::unix::fs::symlink(&outside, workspace.join("link.txt")).unwrap();

        let engine = engine(&workspace);
        let decision = engine.evaluate(&PolicyAction::path(
            "read_file",
            ActionCategory::ReadFile,
            "link.txt",
        ));
        assert!(decision.is_denied(), "{decision:?}");
    }

    #[cfg(unix)]
    #[test]
    fn writing_through_any_symlink_is_denied() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("target.txt"), "x").unwrap();
        std::os::unix::fs::symlink("target.txt", dir.path().join("link.txt")).unwrap();

        let engine = engine(dir.path());
        let decision = engine.evaluate(&write_action("link.txt"));
        assert!(decision.is_denied(), "{decision:?}");
        assert!(decision.reason().unwrap().contains("symlink"));
    }

    #[cfg(unix)]
    #[test]
    fn new_file_inside_symlinked_directory_is_contained() {
        let dir = tempdir().unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        std::os::unix::fs::symlink("real", dir.path().join("alias")).unwrap();

        let engine = engine(dir.path());
        let decision = engine.evaluate(&write_action("alias/new.txt"));
        assert!(decision.requires_approval(), "{decision:?}");
    }

    #[test]
    fn missing_workspace_is_rejected() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert!(matches!(
            PolicyEngine::new(&SecurityConfig::default(), &missing),
            Err(PolicyError::WorkspaceMissing(_))
        ));
    }

    #[test]
    fn normalization_handles_dot_segments() {
        assert_eq!(
            normalize_lexical(Path::new("/a/./b/../c")),
            PathBuf::from("/a/c")
        );
        assert_eq!(
            normalize_lexical(Path::new("/../a")),
            PathBuf::from("/../a")
        );
    }
}
