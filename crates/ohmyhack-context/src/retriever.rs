//! Context retrieval interface.
//!
//! Retrieval is a placeholder in Phase 0. The trait lets a future Tree-sitter or
//! symbol-aware retriever plug in without changing the assembler.

use std::path::PathBuf;

/// A retrieved file candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetrievedFile {
    pub path: PathBuf,
    pub score: u32,
    pub excerpt: Option<String>,
}

/// Produces candidate files for a query.
pub trait ContextRetriever: Send + Sync {
    /// Returns up to `limit` candidates ordered by descending relevance.
    fn retrieve(&self, query: &str, limit: usize) -> Vec<RetrievedFile>;
}

/// Retriever that returns nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopRetriever;

impl ContextRetriever for NoopRetriever {
    fn retrieve(&self, _query: &str, _limit: usize) -> Vec<RetrievedFile> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_returns_nothing() {
        assert!(NoopRetriever.retrieve("auth", 10).is_empty());
    }
}
