//! Structural symbol indexing placeholders.
//!
//! Phase 2 will implement these traits with Tree-sitter. The traits exist now so
//! the context engine and tools can depend on the shape without waiting for the
//! parser integration.

use crate::error::WorkspaceError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Kind of a structural symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Function,
    Method,
    Struct,
    Enum,
    Trait,
    Class,
    Module,
    Variable,
    Unknown,
}

/// One indexed symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub path: PathBuf,
    pub line: u32,
}

/// Structural index for one file or repository.
pub trait SymbolIndex: Send + Sync {
    /// Returns symbols for a file. Implementations may return an empty list when
    /// the language is unsupported.
    fn symbols(&self, path: &Path) -> Result<Vec<Symbol>, WorkspaceError>;
}

/// Placeholder index that reports no symbols.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSymbolIndex;

impl SymbolIndex for NoopSymbolIndex {
    fn symbols(&self, _path: &Path) -> Result<Vec<Symbol>, WorkspaceError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_index_is_empty() {
        assert!(
            NoopSymbolIndex
                .symbols(Path::new("src/lib.rs"))
                .unwrap()
                .is_empty()
        );
    }
}
