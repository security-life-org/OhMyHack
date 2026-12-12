//! Sandbox capability detection and honest isolation reporting.
//!
//! What is actually applied today:
//!
//! - **Workspace containment**: every path is resolved and checked (executor).
//! - **Cleared environment + explicit executables**: no PATH lookup or ambient
//!   credentials for spawned processes.
//! - **Process groups + kill on timeout/cancel**: children are reaped when the
//!   parent gives up on them.
//!
//! What is **not** applied: `no_new_privs` (needs an `unsafe` `pre_exec` hook,
//! which this workspace forbids), Landlock filesystem rules, seccomp filters,
//! user namespaces, cgroups, or containers. `detect_sandbox()` reports kernel
//! availability so `doctor` and the UI never claim isolation the runtime lacks.

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Isolation strength currently applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsolationLevel {
    None,
    /// Human approval + policy checks only.
    ApprovalOnly,
    /// Filesystem operations confined to the workspace.
    WorkspaceBound,
    /// Landlock filesystem restrictions.
    Landlock,
    /// Container or VM boundary.
    Container,
}

impl IsolationLevel {
    /// Stable lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ApprovalOnly => "approval_only",
            Self::WorkspaceBound => "workspace_bound",
            Self::Landlock => "landlock",
            Self::Container => "container",
        }
    }
}

/// Kernel features detected at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxCapabilities {
    /// Landlock LSM is present in `/sys/kernel/security/lsm`.
    pub landlock: bool,
    /// The current process already runs under a seccomp filter.
    pub seccomp: bool,
    /// Unprivileged user namespaces are permitted.
    pub user_namespaces: bool,
}

/// Combined capability and current-isolation report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxStatus {
    pub capabilities: SandboxCapabilities,
    pub filesystem_isolation: IsolationLevel,
    pub process_isolation: IsolationLevel,
}

impl SandboxStatus {
    /// Human-readable honesty note used by `doctor`.
    #[must_use]
    pub const fn notes(self) -> &'static str {
        "workspace containment + approval only; Landlock/seccomp/user-namespace isolation is not applied"
    }

    /// Whether a kernel sandbox (Landlock or seccomp filter) is actually applied.
    ///
    /// Always `false`: the runtime applies no kernel sandbox today. Detection
    /// of availability must never be reported as application.
    #[must_use]
    pub const fn kernel_sandbox_applied(self) -> bool {
        false
    }
}

/// Detects available kernel isolation primitives.
///
/// Detection never enables them. It only informs `doctor` and future policy
/// decisions, so the UI cannot claim isolation the runtime does not apply.
#[must_use]
pub fn detect_sandbox() -> SandboxStatus {
    #[cfg(target_os = "linux")]
    let capabilities = linux::capabilities();
    #[cfg(target_os = "macos")]
    let capabilities = macos::capabilities();
    #[cfg(target_os = "windows")]
    let capabilities = windows::capabilities();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let capabilities = SandboxCapabilities {
        landlock: false,
        seccomp: false,
        user_namespaces: false,
        no_new_privs: false,
    };

    let process_isolation = IsolationLevel::ApprovalOnly;
    SandboxStatus {
        capabilities,
        filesystem_isolation: IsolationLevel::WorkspaceBound,
        process_isolation,
    }
}

/// Linux prctl option name documented for future hardening work.
pub const NO_NEW_PRIVS_LABEL: &str = "PR_SET_NO_NEW_PRIVS";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_never_claims_a_kernel_sandbox() {
        let status = detect_sandbox();
        assert_eq!(status.filesystem_isolation, IsolationLevel::WorkspaceBound);
        assert!(!status.kernel_sandbox_applied());
        assert!(
            status.notes().contains("Landlock"),
            "notes must state what is missing"
        );
    }

    #[test]
    fn level_labels_are_stable() {
        assert_eq!(IsolationLevel::Landlock.as_str(), "landlock");
    }
}
