//! macOS sandbox probe placeholder.
//!
//! `sandbox-exec` / App Sandbox integration is future work. Reporting `false`
//! keeps `doctor` honest on platforms where no isolation is wired yet.

use super::SandboxCapabilities;

pub(super) fn capabilities() -> SandboxCapabilities {
    SandboxCapabilities {
        landlock: false,
        seccomp: false,
        user_namespaces: false,
    }
}
