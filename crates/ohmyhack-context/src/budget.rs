//! Token budgeting.
//!
//! Provider-specific tokenizers are not available for every model, so this
//! module uses a documented `bytes / 4` heuristic with per-message overhead.
//! Provider usage counters stay authoritative for accounting; the budget exists
//! to prevent unbounded prompts.

use ohmyhack_core::util::{estimate_tokens, truncate_utf8};

/// Context priority, lowest number wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Critical,
    High,
    Medium,
    Low,
}

/// Result of allocating text into the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub text: String,
    pub tokens: usize,
    pub truncated: bool,
}

/// Remaining-token accounting for one request.
#[derive(Debug, Clone)]
pub struct ContextBudget {
    total_tokens: usize,
    reserve_tokens: usize,
    used_tokens: usize,
}

impl ContextBudget {
    /// Creates a budget, reserving room for the model response.
    #[must_use]
    pub fn new(total_tokens: usize) -> Self {
        let reserve_tokens = (total_tokens / 10).clamp(128, 1_024).min(total_tokens / 2);
        Self {
            total_tokens,
            reserve_tokens,
            used_tokens: 0,
        }
    }

    /// Total prompt budget.
    #[must_use]
    pub fn total(&self) -> usize {
        self.total_tokens
    }

    /// Tokens reserved for the response.
    #[must_use]
    pub fn reserve(&self) -> usize {
        self.reserve_tokens
    }

    /// Tokens already allocated.
    #[must_use]
    pub fn used(&self) -> usize {
        self.used_tokens
    }

    /// Tokens still available for prompt content.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.total_tokens
            .saturating_sub(self.reserve_tokens)
            .saturating_sub(self.used_tokens)
    }

    /// Allocates text, truncating only when necessary.
    pub fn allocate(&mut self, text: &str) -> Option<Allocation> {
        let remaining = self.remaining();
        if remaining == 0 {
            return None;
        }
        let estimated = estimate_tokens(text);
        if estimated <= remaining {
            self.used_tokens = self.used_tokens.saturating_add(estimated);
            return Some(Allocation {
                text: text.to_owned(),
                tokens: estimated,
                truncated: false,
            });
        }

        // ~4 bytes per token, then snap to a UTF-8 boundary.
        let byte_budget = remaining.saturating_mul(4);
        let (slice, _) = truncate_utf8(text, byte_budget);
        if slice.is_empty() {
            return None;
        }
        let tokens = estimate_tokens(slice);
        self.used_tokens = self.used_tokens.saturating_add(tokens);
        Some(Allocation {
            text: slice.to_owned(),
            tokens,
            truncated: true,
        })
    }

    /// Estimates tokens for a message including role/formatting overhead.
    #[must_use]
    pub fn message_cost(text: &str) -> usize {
        estimate_tokens(text).saturating_add(4)
    }

    /// Consumes an exact token estimate, or returns `false` if it does not fit.
    ///
    /// Used for pre-compacted messages whose structured blocks must be preserved
    /// intact (for example tool-call correlation ids).
    pub fn try_consume(&mut self, tokens: usize) -> bool {
        if tokens <= self.remaining() {
            self.used_tokens = self.used_tokens.saturating_add(tokens);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_text_fits_fully() {
        let mut budget = ContextBudget::new(1_000);
        let allocation = budget.allocate("hello world").unwrap();
        assert!(!allocation.truncated);
        assert_eq!(allocation.text, "hello world");
        assert!(budget.used() > 0);
    }

    #[test]
    fn oversized_text_is_truncated() {
        let mut budget = ContextBudget::new(200);
        let text = "a".repeat(10_000);
        let allocation = budget.allocate(&text).unwrap();
        assert!(allocation.truncated);
        assert!(allocation.text.len() < text.len());
        assert!(budget.remaining() < 200);
    }

    #[test]
    fn exhausted_budget_returns_none() {
        let mut budget = ContextBudget::new(300);
        assert!(budget.allocate(&"a".repeat(10_000)).is_some());
        assert!(budget.allocate("more").is_none());
    }

    #[test]
    fn reserve_is_bounded() {
        assert_eq!(ContextBudget::new(10).reserve(), 5);
        assert_eq!(ContextBudget::new(100_000).reserve(), 1_024);
    }
}
