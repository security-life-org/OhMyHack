//! Conversation history and rendering helpers.

use ohmyhack_core::{Message, MessageRole};

/// Ordered conversation history.
#[derive(Debug, Clone, Default)]
pub struct ConversationHistory {
    messages: Vec<Message>,
}

impl ConversationHistory {
    /// Creates an empty history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a history from messages.
    #[must_use]
    pub fn from_messages(messages: Vec<Message>) -> Self {
        Self { messages }
    }

    /// Appends a message.
    pub fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// Returns all messages.
    #[must_use]
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// Number of messages.
    #[must_use]
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    /// Whether the history is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Renders the history as a plain-text transcript.
    #[must_use]
    pub fn render(&self) -> String {
        self.messages
            .iter()
            .map(|message| format!("{}: {}", message.role, message.text()))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Returns the most recent `limit` messages, preserving order.
    #[must_use]
    pub fn recent(&self, limit: usize) -> Vec<Message> {
        let start = self.messages.len().saturating_sub(limit);
        self.messages[start..].to_vec()
    }

    /// Returns all messages authored by a specific role.
    #[must_use]
    pub fn by_role(&self, role: MessageRole) -> Vec<&Message> {
        self.messages
            .iter()
            .filter(|message| message.role == role)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_preserves_order() {
        let history = ConversationHistory::from_messages(vec![
            Message::user("one"),
            Message::assistant("two"),
            Message::user("three"),
        ]);
        let recent = history.recent(2);
        assert_eq!(recent[0].text(), "two");
        assert_eq!(recent[1].text(), "three");
        assert_eq!(history.len(), 3);
    }

    #[test]
    fn render_includes_roles() {
        let history = ConversationHistory::from_messages(vec![Message::user("hello")]);
        assert_eq!(history.render(), "user: hello");
    }
}
