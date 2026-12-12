//! Repository context representation independent of the workspace crate.
//!
//! The agent builds this from a workspace snapshot and passes it to the context
//! assembler; the context crate does not depend on workspace scanning.

/// Summary of the repository for prompt assembly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryContext {
    pub root: String,
    pub summary: String,
}

impl RepositoryContext {
    /// Builds a repository context from a root and pre-rendered summary.
    #[must_use]
    pub fn new(root: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            summary: summary.into(),
        }
    }

    /// Renders the context for a system message.
    #[must_use]
    pub fn render(&self) -> String {
        format!("Repository root: {}\n{}", self.root, self.summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_root_and_summary() {
        let context = RepositoryContext::new("/repo", "Rust project");
        assert_eq!(context.render(), "Repository root: /repo\nRust project");
    }
}
