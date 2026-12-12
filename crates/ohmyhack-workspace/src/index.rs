//! Snapshot-backed workspace index.
//!
//! This is intentionally a thin layer: no vector database and no background
//! watcher in Phase 0. Tree-sitter and incremental indexing arrive in Phase 2.

use crate::discovery::WorkspaceRoot;
use crate::error::WorkspaceError;
use crate::scanner::{self, ScanOptions, WorkspaceSnapshot};

/// A workspace root plus its last snapshot.
#[derive(Debug, Clone)]
pub struct WorkspaceIndex {
    root: WorkspaceRoot,
    snapshot: WorkspaceSnapshot,
}

impl WorkspaceIndex {
    /// Builds an index with default scan options.
    pub fn build(root: WorkspaceRoot) -> Result<Self, WorkspaceError> {
        let snapshot = scanner::scan(&root, &ScanOptions::default())?;
        Ok(Self { root, snapshot })
    }

    /// Builds an index with explicit options.
    pub fn build_with(root: WorkspaceRoot, options: &ScanOptions) -> Result<Self, WorkspaceError> {
        let snapshot = scanner::scan(&root, options)?;
        Ok(Self { root, snapshot })
    }

    /// Workspace root.
    #[must_use]
    pub fn root(&self) -> &WorkspaceRoot {
        &self.root
    }

    /// Last scanned snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &WorkspaceSnapshot {
        &self.snapshot
    }
}
