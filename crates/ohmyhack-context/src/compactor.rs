//! History compaction.
//!
//! Compaction keeps the newest messages that fit the prompt budget. It never
//! rewrites or summarizes content silently; dropped messages are reported so
//! the runtime can audit the decision.

use crate::budget::ContextBudget;
use ohmyhack_core::Message;

/// Result of compacting a conversation.
#[derive(Debug, Clone, PartialEq)]
pub struct CompactionResult {
    pub messages: Vec<Message>,
    pub dropped: usize,
    pub estimated_tokens: usize,
}

/// Keeps the newest messages within `max_tokens`, preserving at least
/// `keep_recent` messages when the budget allows.
#[must_use]
pub fn compact(messages: &[Message], max_tokens: usize, keep_recent: usize) -> CompactionResult {
    let minimum = keep_recent.max(1).min(messages.len());
    let mut kept_reversed = Vec::new();
    let mut estimated_tokens = 0usize;

    for message in messages.iter().rev() {
        let cost = ContextBudget::message_cost(&message.text());
        let would_exceed = estimated_tokens.saturating_add(cost) > max_tokens;
        if would_exceed && kept_reversed.len() >= minimum {
            break;
        }
        kept_reversed.push(message.clone());
        estimated_tokens = estimated_tokens.saturating_add(cost);
        if estimated_tokens >= max_tokens {
            break;
        }
    }

    kept_reversed.reverse();
    let dropped = messages.len().saturating_sub(kept_reversed.len());
    CompactionResult {
        messages: kept_reversed,
        dropped,
        estimated_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation() -> Vec<Message> {
        vec![
            Message::user("one"),
            Message::assistant("two"),
            Message::user("three"),
            Message::assistant("four"),
        ]
    }

    #[test]
    fn keeps_recent_messages_within_budget() {
        let result = compact(&conversation(), 100, 2);
        assert_eq!(result.messages.len(), 4);
        assert_eq!(result.dropped, 0);
    }

    #[test]
    fn tiny_budget_drops_oldest() {
        let result = compact(&conversation(), 10, 1);
        assert_eq!(result.messages.last().unwrap().text(), "four");
        assert!(result.dropped >= 1);
    }

    #[test]
    fn empty_history_is_stable() {
        let result = compact(&[], 100, 2);
        assert!(result.messages.is_empty());
        assert_eq!(result.dropped, 0);
        assert_eq!(result.estimated_tokens, 0);
    }

    #[test]
    fn newest_message_is_always_kept() {
        let result = compact(&conversation(), 1, 0);
        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].text(), "four");
    }
}
