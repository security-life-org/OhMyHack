//! Skip-directory configuration shared by the scanner.

use std::collections::BTreeSet;

/// Directories skipped even when not covered by `.gitignore`.
pub const DEFAULT_SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".idea",
    ".vscode",
    ".next",
    ".cache",
    "vendor",
];

/// Builds the effective skip set from defaults plus user additions.
#[must_use]
pub fn skip_dir_set(extra: &[String]) -> BTreeSet<String> {
    DEFAULT_SKIP_DIRS
        .iter()
        .map(|name| (*name).to_owned())
        .chain(extra.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_include_vcs_and_build_output() {
        let set = skip_dir_set(&[]);
        assert!(set.contains(".git"));
        assert!(set.contains("target"));
        assert!(set.contains("node_modules"));
    }

    #[test]
    fn extra_directories_are_appended() {
        let set = skip_dir_set(&["coverage".to_owned()]);
        assert!(set.contains("coverage"));
    }
}
