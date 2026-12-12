//! Simple lexical relevance scoring.
//!
//! Phase 0 deliberately avoids embeddings and vector databases. This scorer
//! ranks candidate paths by query-term overlap and is used by future retrieval
//! improvements, not by the default context assembler.

use std::collections::BTreeSet;

/// Scores a path against a query using case-insensitive term overlap.
#[must_use]
pub fn score_path(query: &str, path: &str) -> u32 {
    let terms: BTreeSet<String> = query
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|term| term.len() > 2)
        .map(|term| term.to_ascii_lowercase())
        .collect();
    if terms.is_empty() {
        return 0;
    }
    let haystack = path.to_ascii_lowercase();
    let mut score = 0u32;
    let mut matched = 0usize;
    for term in &terms {
        if haystack.contains(term) {
            score = score.saturating_add(10);
            matched += 1;
        }
    }
    // Full term coverage is a strong signal even when separators in the path
    // (`authentication/middleware`) stop the literal phrase from matching.
    if matched == terms.len() {
        score = score.saturating_add(25);
    }
    if haystack.contains(&query.to_ascii_lowercase()) {
        score = score.saturating_add(25);
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_path_mention_scores_highest() {
        let score = score_path(
            "authentication middleware",
            "src/authentication/middleware.rs",
        );
        assert!(score >= 45);
    }

    #[test]
    fn unrelated_paths_score_zero() {
        assert_eq!(score_path("auth", "docs/readme.md"), 0);
    }

    #[test]
    fn short_terms_are_ignored() {
        assert_eq!(score_path("a b", "a.rs"), 0);
    }
}
