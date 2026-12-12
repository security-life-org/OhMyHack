//! Explicitly opened, text-only history for live completions.
//!
//! Use a trusted, user-owned directory and one active writer per file. History
//! is plaintext and may contain sensitive user or model text. This is separate
//! from audit sessions and stores no provider credentials or tool data.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use ohmyhack_core::Message;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

const VERSION: u32 = 1;
const MAX_TURNS: usize = 16;
const MAX_MESSAGE_BYTES: usize = 8 * 1024;
const MAX_REQUEST_TEXT_BYTES: usize = 32 * 1024;
// JSON escapes may expand some characters to six bytes.
const MAX_FILE_BYTES: usize = 6 * (MAX_REQUEST_TEXT_BYTES + 3 * 2048) + 2048;

/// Exact identity of the completion request; do not substitute a base URL
/// or the model reported by the response for the actual request values.
#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveDestination {
    provider: String,
    endpoint: String,
    model: String,
}

impl LiveDestination {
    /// Takes the effective provider name, validated completion URL, and requested model.
    pub fn new(provider: &str, endpoint: &str, model: &str) -> Result<Self, LiveError> {
        if [provider, endpoint, model]
            .iter()
            .any(|s| s.is_empty() || s.len() > 2048 || s.chars().any(char::is_whitespace))
            || endpoint.contains(['@', '?', '#'])
            || !endpoint.starts_with("https://") && !endpoint.starts_with("http://")
        {
            return Err(LiveError::InvalidDestination);
        }
        Ok(Self {
            provider: provider.into(),
            endpoint: endpoint.into(),
            model: model.into(),
        })
    }
}

/// Errors deliberately omit transcript text and destination values.
#[derive(Debug, thiserror::Error)]
pub enum LiveError {
    #[error("invalid live conversation destination")]
    InvalidDestination,
    #[error(
        "live conversation belongs to a different provider, endpoint, or model; use another history file"
    )]
    DestinationMismatch,
    #[error("invalid or unsupported live conversation file")]
    InvalidHistory,
    #[error("live conversation file changed since it was opened; reopen it before saving")]
    HistoryChanged,
    #[error("live conversation messages must be at most {MAX_MESSAGE_BYTES} UTF-8 bytes each")]
    MessageTooLarge,
    #[error("live conversation file I/O failed: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    prompt: String,
    reply: String,
}

impl Turn {
    fn bytes(&self) -> usize {
        self.prompt.len() + self.reply.len()
    }
}

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    version: u32,
    destination: LiveDestination,
    turns: Vec<Turn>,
}

/// An opt-in conversation snapshot. Opening a missing file doesn't create it;
/// only a successful `record` writes history.
pub struct LiveConversation {
    path: PathBuf,
    history: History,
    exists: bool,
}

impl std::fmt::Debug for LiveDestination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveDestination").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for LiveConversation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveConversation").finish_non_exhaustive()
    }
}

impl LiveConversation {
    /// Opens an existing transcript, or prepares a new one without writing.
    pub fn open(path: impl AsRef<Path>, destination: &LiveDestination) -> Result<Self, LiveError> {
        let path = std::path::absolute(path)?;
        let loaded = read_history(&path)?;
        let exists = loaded.is_some();
        let history = loaded.unwrap_or_else(|| History {
            version: VERSION,
            destination: destination.clone(),
            turns: Vec::new(),
        });
        let conversation = Self {
            path,
            history,
            exists,
        };
        conversation.check_destination(destination)?;
        Ok(conversation)
    }

    fn check_destination(&self, destination: &LiveDestination) -> Result<(), LiveError> {
        if self.history.destination != *destination {
            return Err(LiveError::DestinationMismatch);
        }
        Ok(())
    }

    /// Builds request messages for the same destination, replaying only the
    /// newest complete turns that fit alongside the new prompt.
    pub fn messages(
        &self,
        destination: &LiveDestination,
        prompt: &str,
    ) -> Result<Vec<Message>, LiveError> {
        self.check_destination(destination)?;
        check_message(prompt)?;
        let start = suffix_start(&self.history.turns, MAX_REQUEST_TEXT_BYTES - prompt.len());
        let mut messages = Vec::with_capacity(2 * (self.history.turns.len() - start) + 1);
        for turn in &self.history.turns[start..] {
            messages.push(Message::user(&turn.prompt));
            messages.push(Message::assistant(&turn.reply));
        }
        messages.push(Message::user(prompt));
        Ok(messages)
    }

    /// Saves a successful text-only exchange. Oversized messages are rejected
    /// without writing; old complete turns are evicted to stay within bounds.
    pub fn record(
        &mut self,
        destination: &LiveDestination,
        prompt: &str,
        reply: &str,
    ) -> Result<(), LiveError> {
        self.check_destination(destination)?;
        check_message(prompt)?;
        check_message(reply)?;
        if read_history(&self.path)?.as_ref() != self.exists.then_some(&self.history) {
            return Err(LiveError::HistoryChanged);
        }
        let mut history = self.history.clone();
        history.turns.push(Turn {
            prompt: prompt.into(),
            reply: reply.into(),
        });
        let start = suffix_start(&history.turns, MAX_REQUEST_TEXT_BYTES);
        history.turns.drain(..start);
        let encoded = serde_json::to_vec(&history).map_err(|_| LiveError::InvalidHistory)?;
        if encoded.len() > MAX_FILE_BYTES {
            return Err(LiveError::InvalidHistory);
        }
        let parent = self.path.parent().ok_or(LiveError::InvalidHistory)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        temp.write_all(&encoded)?;
        temp.as_file().sync_all()?;
        if self.exists {
            temp.persist(&self.path).map_err(|e| e.error)?;
        } else {
            temp.persist_noclobber(&self.path).map_err(|e| e.error)?;
        }
        self.history = history;
        self.exists = true;
        Ok(())
    }
}

fn check_message(text: &str) -> Result<(), LiveError> {
    if text.len() > MAX_MESSAGE_BYTES {
        return Err(LiveError::MessageTooLarge);
    }
    Ok(())
}

fn suffix_start(turns: &[Turn], mut budget: usize) -> usize {
    let count = turns
        .iter()
        .rev()
        .take(MAX_TURNS)
        .take_while(|turn| {
            if let Some(remaining) = budget.checked_sub(turn.bytes()) {
                budget = remaining;
                true
            } else {
                false
            }
        })
        .count();
    turns.len() - count
}

fn read_history(path: &Path) -> Result<Option<History>, LiveError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(LiveError::InvalidHistory);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(LiveError::InvalidHistory);
        }
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(LiveError::InvalidHistory);
    }
    let history: History = serde_json::from_slice(&bytes).map_err(|_| LiveError::InvalidHistory)?;
    if history.version != VERSION
        || history
            .turns
            .iter()
            .any(|t| check_message(&t.prompt).is_err() || check_message(&t.reply).is_err())
        || suffix_start(&history.turns, MAX_REQUEST_TEXT_BYTES) != 0
    {
        return Err(LiveError::InvalidHistory);
    }
    Ok(Some(history))
}
