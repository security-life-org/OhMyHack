//! Linux sandbox capability probes.

use super::SandboxCapabilities;
use std::fs;

pub(super) fn capabilities() -> SandboxCapabilities {
    SandboxCapabilities {
        landlock: landlock_available(),
        seccomp: seccomp_available(),
        user_namespaces: user_namespaces_available(),
    }
}

fn landlock_available() -> bool {
    fs::read_to_string("/sys/kernel/security/lsm")
        .map(|lsm| lsm.split(',').any(|entry| entry.trim() == "landlock"))
        .unwrap_or(false)
}

fn seccomp_available() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("Seccomp:"))
                .map(str::to_owned)
        })
        .is_some_and(|line| {
            line.split_whitespace()
                .nth(1)
                .is_some_and(|mode| mode != "0")
        })
}

fn user_namespaces_available() -> bool {
    fs::read_to_string("/proc/sys/user/max_user_namespaces")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .is_some_and(|maximum| maximum > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_never_panic_on_this_host() {
        let caps = capabilities();
        let _ = caps.landlock || caps.seccomp || caps.user_namespaces || !caps.landlock;
    }
}
