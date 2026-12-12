//! Environment allowlisting for child processes.
//!
//! Child processes are spawned with a cleared environment. Only an explicit
//! allowlist from the parent environment is forwarded, plus per-command
//! variables that the caller requested and the policy permits.

use crate::error::ProcessError;
use std::collections::{BTreeMap, BTreeSet};
use std::env;

/// Variables commonly required by build tools and terminals.
pub const DEFAULT_ALLOWED: &[&str] = &[
    "HOME", "LANG", "LC_ALL", "LC_CTYPE", "PATH", "SHELL", "TERM", "TMPDIR", "USER",
];

/// Allowlist applied to every spawned process.
#[derive(Debug, Clone)]
pub struct EnvPolicy {
    allowed: BTreeSet<String>,
}

impl Default for EnvPolicy {
    fn default() -> Self {
        Self::new(DEFAULT_ALLOWED.iter().copied())
    }
}

impl EnvPolicy {
    /// Builds a policy from an allowlist.
    pub fn new(allowed: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed: allowed.into_iter().map(Into::into).collect(),
        }
    }

    /// Returns whether a variable may be forwarded.
    #[must_use]
    pub fn is_allowed(&self, name: &str) -> bool {
        self.allowed.contains(name)
    }

    /// Returns the allowlisted subset of the current process environment.
    #[must_use]
    pub fn base_environment(&self) -> BTreeMap<String, String> {
        env::vars_os()
            .filter_map(|(name, value)| {
                let name = name.to_string_lossy().into_owned();
                if self.allowed.contains(&name) {
                    Some((name, value.to_string_lossy().into_owned()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Validates and returns caller-requested variables.
    pub fn requested(
        &self,
        requested: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, ProcessError> {
        let mut out = BTreeMap::new();
        for (name, value) in requested {
            if !self.allowed.contains(name) {
                return Err(ProcessError::EnvNotAllowed(name.clone()));
            }
            out.insert(name.clone(), value.clone());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_allows_path_but_not_arbitrary_variables() {
        let policy = EnvPolicy::default();
        assert!(policy.is_allowed("PATH"));
        assert!(!policy.is_allowed("AWS_SECRET_ACCESS_KEY"));
    }

    #[test]
    fn requested_variables_must_be_allowlisted() {
        let policy = EnvPolicy::new(["PATH"]);
        let mut requested = BTreeMap::new();
        requested.insert("PATH".into(), "/usr/bin".into());
        assert_eq!(
            policy.requested(&requested).unwrap().get("PATH").unwrap(),
            "/usr/bin"
        );

        requested.insert("TOKEN".into(), "secret".into());
        assert!(matches!(
            policy.requested(&requested),
            Err(ProcessError::EnvNotAllowed(name)) if name == "TOKEN"
        ));
    }

    #[test]
    fn base_environment_is_filtered() {
        let policy = EnvPolicy::new(["PATH"]);
        let environment = policy.base_environment();
        assert!(environment.keys().all(|name| name == "PATH"));
    }
}
