//! Windows sandbox probe placeholder.
//!
//! Job objects and restricted tokens are future work.

use super::SandboxCapabilities;

pub(super) fn capabilities() -> SandboxCapabilities {
    SandboxCapabilities {
        landlock: false,
        seccomp: false,
        user_namespaces: false,
    }
}
