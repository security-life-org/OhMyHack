//! UI state and key handling, independent of rendering.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// Maximum retained messages; older entries are dropped.
pub const MAX_MESSAGES: usize = 500;

/// Who authored a rendered message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiRole {
    User,
    Assistant,
    System,
    Error,
}

impl UiRole {
    /// Short label shown in the transcript.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::User => "you",
            Self::Assistant => "agent",
            Self::System => "system",
            Self::Error => "error",
        }
    }
}

/// One message in the transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiMessage {
    pub role: UiRole,
    pub text: String,
}

impl UiMessage {
    /// Builds a message.
    #[must_use]
    pub fn new(role: UiRole, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
        }
    }
}

/// What the terminal loop should do after a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    None,
    Submit(String),
    Quit,
}

/// Complete shell state.
#[derive(Debug, Clone)]
pub struct AppState {
    messages: Vec<UiMessage>,
    input: String,
    status: String,
    selected: Option<usize>,
    should_quit: bool,
}

impl AppState {
    /// Creates a shell state with an initial honest notice.
    #[must_use]
    pub fn new(status: impl Into<String>) -> Self {
        let mut state = Self {
            messages: Vec::new(),
            input: String::new(),
            status: status.into(),
            selected: None,
            should_quit: false,
        };
        state.push_system(
            "Phase 0 shell. The agent loop is not connected: messages stay in this UI.",
        );
        state
    }

    /// Transcript messages.
    #[must_use]
    pub fn messages(&self) -> &[UiMessage] {
        &self.messages
    }

    /// Current input line.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    pub(crate) fn set_input(&mut self, input: String) {
        self.input = input;
    }

    pub(crate) fn clear_messages(&mut self) {
        self.messages.clear();
        self.selected = None;
    }

    /// Current status line.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Selected transcript index, used by the list widget for scrolling.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Whether the user asked to quit.
    #[must_use]
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Replaces the status line.
    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
    }

    /// Appends a system message.
    pub fn push_system(&mut self, text: impl Into<String>) {
        self.push(UiRole::System, text);
    }

    /// Appends an assistant message.
    pub fn push_assistant(&mut self, text: impl Into<String>) {
        self.push(UiRole::Assistant, text);
    }

    /// Appends an error message.
    pub fn push_error(&mut self, text: impl Into<String>) {
        self.push(UiRole::Error, text);
    }

    /// Appends a message and follows the newest entry.
    pub fn push(&mut self, role: UiRole, text: impl Into<String>) {
        self.messages.push(UiMessage::new(role, text));
        if self.messages.len() > MAX_MESSAGES {
            let overflow = self.messages.len() - MAX_MESSAGES;
            self.messages.drain(0..overflow);
        }
        self.selected = self.messages.len().checked_sub(1);
    }

    /// Handles one key event.
    pub fn handle_key(&mut self, key: KeyEvent) -> UiAction {
        if key.kind == KeyEventKind::Release {
            return UiAction::None;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        match key.code {
            KeyCode::Esc => {
                self.should_quit = true;
                UiAction::Quit
            }
            KeyCode::Char('c') if control => {
                self.should_quit = true;
                UiAction::Quit
            }
            KeyCode::Enter => {
                let text = self.input.trim().to_owned();
                if text.is_empty() {
                    return UiAction::None;
                }
                self.input.clear();
                self.push(UiRole::User, text.clone());
                UiAction::Submit(text)
            }
            KeyCode::Backspace => {
                self.input.pop();
                UiAction::None
            }
            KeyCode::Up => {
                self.select_previous(1);
                UiAction::None
            }
            KeyCode::Down => {
                self.select_next(1);
                UiAction::None
            }
            KeyCode::PageUp => {
                self.select_previous(5);
                UiAction::None
            }
            KeyCode::PageDown => {
                self.select_next(5);
                UiAction::None
            }
            KeyCode::End => {
                self.selected = self.messages.len().checked_sub(1);
                UiAction::None
            }
            KeyCode::Home => {
                self.selected = (!self.messages.is_empty()).then_some(0);
                UiAction::None
            }
            KeyCode::Char(character) if !control && !alt => {
                self.input.push(character);
                UiAction::None
            }
            _ => UiAction::None,
        }
    }

    fn select_previous(&mut self, steps: usize) {
        let Some(selected) = self.selected else {
            return;
        };
        self.selected = Some(selected.saturating_sub(steps));
    }

    fn select_next(&mut self, steps: usize) {
        if self.messages.is_empty() {
            return;
        }
        let current = self.selected.unwrap_or(0);
        self.selected = Some((current + steps).min(self.messages.len() - 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn typing_and_backspace_update_input() {
        let mut state = AppState::new("ready");
        state.handle_key(key(KeyCode::Char('h')));
        state.handle_key(key(KeyCode::Char('i')));
        assert_eq!(state.input(), "hi");
        state.handle_key(key(KeyCode::Backspace));
        assert_eq!(state.input(), "h");
    }

    #[test]
    fn enter_submits_and_clears_input() {
        let mut state = AppState::new("ready");
        for character in "hello".chars() {
            state.handle_key(key(KeyCode::Char(character)));
        }
        let action = state.handle_key(key(KeyCode::Enter));
        assert_eq!(action, UiAction::Submit("hello".into()));
        assert!(state.input().is_empty());
        assert_eq!(state.messages().last().unwrap().role, UiRole::User);
        assert_eq!(state.messages().last().unwrap().text, "hello");
    }

    #[test]
    fn whitespace_only_submission_is_ignored() {
        let mut state = AppState::new("ready");
        state.handle_key(key(KeyCode::Char(' ')));
        assert_eq!(state.handle_key(key(KeyCode::Enter)), UiAction::None);
        assert_eq!(state.messages().len(), 1);
    }

    #[test]
    fn escape_and_ctrl_c_quit() {
        let mut state = AppState::new("ready");
        assert_eq!(state.handle_key(key(KeyCode::Esc)), UiAction::Quit);
        assert!(state.should_quit());

        let mut state = AppState::new("ready");
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(state.handle_key(ctrl_c), UiAction::Quit);
    }

    #[test]
    fn control_characters_are_not_inserted() {
        let mut state = AppState::new("ready");
        let ctrl_a = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL);
        state.handle_key(ctrl_a);
        assert!(state.input().is_empty());
    }

    #[test]
    fn navigation_selects_messages() {
        let mut state = AppState::new("ready");
        for message in ["one", "two", "three"] {
            state.push_system(message);
        }
        assert_eq!(state.selected(), Some(3));
        state.handle_key(key(KeyCode::Up));
        assert_eq!(state.selected(), Some(2));
        state.handle_key(key(KeyCode::Home));
        assert_eq!(state.selected(), Some(0));
        state.handle_key(key(KeyCode::PageDown));
        assert_eq!(state.selected(), Some(3));
        state.handle_key(key(KeyCode::End));
        assert_eq!(state.selected(), Some(3));
    }

    #[test]
    fn transcript_is_bounded() {
        let mut state = AppState::new("ready");
        for index in 0..(MAX_MESSAGES + 10) {
            state.push_system(format!("message {index}"));
        }
        assert_eq!(state.messages().len(), MAX_MESSAGES);
        assert!(state.messages().last().unwrap().text.contains("509"));
    }
}
