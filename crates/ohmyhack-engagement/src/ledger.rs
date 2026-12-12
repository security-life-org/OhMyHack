//! Append-only, hash-chained audit ledger.
//!
//! Each line is one JSON object. The hash covers the previous hash and every
//! field except the hash itself. A single-writer lock file serializes appends;
//! readers always verify the full chain before returning entries.

use crate::{
    EngagementError,
    model::{ActionKind, format_rfc3339, parse_rfc3339, validate_id},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};
use time::OffsetDateTime;

const GENESIS: &str = "genesis";
const LOCK_FILE: &str = "ledger.lock";
const LEDGER_FILE: &str = "ledger.jsonl";
const LOCK_RETRY: Duration = Duration::from_millis(25);
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
const STALE_LOCK_AFTER: Duration = Duration::from_secs(60);
const MAX_ACTOR: usize = 100;
const MAX_EVENT: usize = 64;

/// One verified ledger entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerEntry {
    /// Zero-based monotonic sequence number.
    pub seq: u64,
    /// RFC 3339 UTC timestamp.
    pub at: String,
    /// Engagement id the event belongs to.
    pub engagement: String,
    /// Dotted event name such as `approval.granted`.
    pub event: String,
    /// Operator or component that recorded the event.
    pub actor: String,
    /// Structured event data; never contains prompts or credentials.
    pub detail: Value,
    /// Hash of the previous entry, or `genesis` for the first entry.
    pub prev: String,
    /// SHA-256 of the canonical entry body.
    pub hash: String,
}

/// Result of verifying the ledger chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerStatus {
    /// Number of verified entries.
    pub entries: usize,
    /// Hash of the newest entry.
    pub head: Option<String>,
}

/// A single-use action approval recorded in the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRecord {
    /// Opaque token.
    pub token: String,
    /// Engagement the approval belongs to.
    pub engagement: String,
    /// Approved action kind.
    pub kind: ActionKind,
    /// Approved action target as supplied by the operator.
    pub target: String,
    /// Approved method, when the action is method-specific.
    pub method: Option<String>,
    /// When the approval was granted.
    pub granted_at: String,
    /// When the approval expires.
    pub expires_at: String,
    /// Whether the token was already consumed.
    pub used: bool,
    /// Whether the token was explicitly revoked.
    pub revoked: bool,
}

/// Append-only ledger bound to one workspace audit directory.
#[derive(Debug, Clone)]
pub struct Ledger {
    path: PathBuf,
    lock_path: PathBuf,
}

impl Ledger {
    pub(crate) fn new(directory: PathBuf) -> Self {
        let path = directory.join(LEDGER_FILE);
        let lock_path = directory.join(LOCK_FILE);
        Self { path, lock_path }
    }

    /// Path of the JSON Lines file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads and verifies every entry.
    pub fn entries(&self) -> Result<Vec<LedgerEntry>, EngagementError> {
        self.read_verified()
    }

    /// Verifies the chain and reports its size.
    pub fn verify(&self) -> Result<LedgerStatus, EngagementError> {
        let entries = self.read_verified()?;
        Ok(LedgerStatus {
            entries: entries.len(),
            head: entries.last().map(|entry| entry.hash.clone()),
        })
    }

    /// Appends one event after verifying the existing chain.
    pub fn append(
        &self,
        engagement: &str,
        event: &str,
        actor: &str,
        detail: Value,
    ) -> Result<LedgerEntry, EngagementError> {
        validate_id(engagement)?;
        if event.is_empty()
            || event.len() > MAX_EVENT
            || !event
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.')
        {
            return Err(EngagementError::Storage(format!(
                "invalid ledger event name `{event}`"
            )));
        }
        if actor.trim().is_empty() || actor.len() > MAX_ACTOR || actor.chars().any(char::is_control)
        {
            return Err(EngagementError::Storage(
                "ledger actor is empty or contains control characters".into(),
            ));
        }
        let _guard = self.lock()?;
        let entries = self.read_verified()?;
        let seq = entries.last().map_or(0, |entry| entry.seq + 1);
        let prev = entries
            .last()
            .map_or_else(|| GENESIS.to_owned(), |entry| entry.hash.clone());
        let mut entry = LedgerEntry {
            seq,
            at: format_rfc3339(OffsetDateTime::now_utc()),
            engagement: engagement.to_owned(),
            event: event.to_owned(),
            actor: actor.to_owned(),
            detail,
            prev,
            hash: String::new(),
        };
        entry.hash = entry_hash(&entry)?;
        self.append_line(&entry)?;
        Ok(entry)
    }

    /// Reconstructs approval state from the ledger.
    pub fn approvals(&self) -> Result<Vec<ApprovalRecord>, EngagementError> {
        let entries = self.read_verified()?;
        let mut approvals: Vec<ApprovalRecord> = Vec::new();
        let mut index: BTreeMap<String, usize> = BTreeMap::new();
        for entry in entries {
            match entry.event.as_str() {
                "approval.granted" => {
                    let approval = ApprovalRecord::from_entry(&entry)?;
                    if index.contains_key(&approval.token) {
                        return Err(EngagementError::LedgerInvalid {
                            index: entry.seq as usize,
                            reason: format!("duplicate approval token `{}`", approval.token),
                        });
                    }
                    index.insert(approval.token.clone(), approvals.len());
                    approvals.push(approval);
                }
                "approval.used" => {
                    let token = detail_string(&entry, "token")?;
                    let position =
                        index
                            .get(&token)
                            .ok_or_else(|| EngagementError::LedgerInvalid {
                                index: entry.seq as usize,
                                reason: format!("approval.used references unknown token `{token}`"),
                            })?;
                    if approvals[*position].used {
                        return Err(EngagementError::LedgerInvalid {
                            index: entry.seq as usize,
                            reason: format!("approval `{token}` was used more than once"),
                        });
                    }
                    approvals[*position].used = true;
                }
                "approval.revoked" => {
                    let token = detail_string(&entry, "token")?;
                    let position =
                        index
                            .get(&token)
                            .ok_or_else(|| EngagementError::LedgerInvalid {
                                index: entry.seq as usize,
                                reason: format!(
                                    "approval.revoked references unknown token `{token}`"
                                ),
                            })?;
                    approvals[*position].revoked = true;
                }
                _ => {}
            }
        }
        Ok(approvals)
    }

    /// Finds one approval by token.
    pub fn find_approval(&self, token: &str) -> Result<Option<ApprovalRecord>, EngagementError> {
        Ok(self
            .approvals()?
            .into_iter()
            .find(|approval| approval.token == token))
    }

    fn read_verified(&self) -> Result<Vec<LedgerEntry>, EngagementError> {
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(EngagementError::Storage(format!(
                    "refusing to read symlinked audit ledger: {}",
                    self.path.display()
                )));
            }
            Ok(metadata) if !metadata.is_file() => {
                return Err(EngagementError::Storage(format!(
                    "audit ledger is not a regular file: {}",
                    self.path.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        }
        let text = fs::read_to_string(&self.path)?;
        let mut entries = Vec::new();
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let entry: LedgerEntry =
                serde_json::from_str(line).map_err(|error| EngagementError::LedgerInvalid {
                    index,
                    reason: format!("invalid JSON: {error}"),
                })?;
            entries.push(entry);
        }
        verify_entries(&entries)?;
        Ok(entries)
    }

    fn append_line(&self, entry: &LedgerEntry) -> Result<(), EngagementError> {
        let text = serde_json::to_string(entry)
            .map_err(|error| EngagementError::Serialization(error.to_string()))?;
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&self.path)?;
        writeln!(file, "{text}")?;
        file.sync_data()?;
        Ok(())
    }

    fn lock(&self) -> Result<LockGuard, EngagementError> {
        let started = Instant::now();
        loop {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&self.lock_path)
            {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    let _ = file.sync_all();
                    return Ok(LockGuard {
                        path: self.lock_path.clone(),
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if is_stale(&self.lock_path) {
                        let _ = fs::remove_file(&self.lock_path);
                        continue;
                    }
                    if started.elapsed() > LOCK_TIMEOUT {
                        return Err(EngagementError::Storage(format!(
                            "audit ledger is locked by another process: {}",
                            self.lock_path.display()
                        )));
                    }
                    thread::sleep(LOCK_RETRY);
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age > STALE_LOCK_AFTER)
}

#[derive(Serialize)]
struct HashInput<'a> {
    seq: u64,
    at: &'a str,
    engagement: &'a str,
    event: &'a str,
    actor: &'a str,
    detail: &'a Value,
    prev: &'a str,
}

fn entry_hash(entry: &LedgerEntry) -> Result<String, EngagementError> {
    let input = HashInput {
        seq: entry.seq,
        at: &entry.at,
        engagement: &entry.engagement,
        event: &entry.event,
        actor: &entry.actor,
        detail: &entry.detail,
        prev: &entry.prev,
    };
    let bytes = serde_json::to_vec(&input)
        .map_err(|error| EngagementError::Serialization(error.to_string()))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

fn verify_entries(entries: &[LedgerEntry]) -> Result<(), EngagementError> {
    let mut previous = GENESIS;
    for (index, entry) in entries.iter().enumerate() {
        if entry.seq != index as u64 {
            return Err(EngagementError::LedgerInvalid {
                index,
                reason: format!("expected sequence {index}, found {}", entry.seq),
            });
        }
        if entry.prev != previous {
            return Err(EngagementError::LedgerInvalid {
                index,
                reason: "previous hash does not match the prior entry".into(),
            });
        }
        if parse_rfc3339(&entry.at).is_err() {
            return Err(EngagementError::LedgerInvalid {
                index,
                reason: format!("timestamp `{}` is not RFC 3339", entry.at),
            });
        }
        let expected = entry_hash(entry)?;
        if entry.hash != expected {
            return Err(EngagementError::LedgerInvalid {
                index,
                reason: "entry hash does not match its contents".into(),
            });
        }
        previous = &entry.hash;
    }
    Ok(())
}

impl ApprovalRecord {
    fn from_entry(entry: &LedgerEntry) -> Result<Self, EngagementError> {
        let token = detail_string(entry, "token")?;
        let kind = match detail_string(entry, "kind")?.as_str() {
            "observe" => ActionKind::Observe,
            "validate" => ActionKind::Validate,
            "intrusive" => ActionKind::Intrusive,
            other => {
                return Err(EngagementError::LedgerInvalid {
                    index: entry.seq as usize,
                    reason: format!("unknown approval kind `{other}`"),
                });
            }
        };
        let target = detail_string(entry, "target")?;
        let method = entry
            .detail
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let expires_at = detail_string(entry, "expires_at")?;
        parse_rfc3339(&expires_at).map_err(|_| EngagementError::LedgerInvalid {
            index: entry.seq as usize,
            reason: format!("approval expiry `{expires_at}` is not RFC 3339"),
        })?;
        Ok(Self {
            token,
            engagement: entry.engagement.clone(),
            kind,
            target,
            method,
            granted_at: entry.at.clone(),
            expires_at,
            used: false,
            revoked: false,
        })
    }
}

fn detail_string(entry: &LedgerEntry, field: &str) -> Result<String, EngagementError> {
    entry
        .detail
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| EngagementError::LedgerInvalid {
            index: entry.seq as usize,
            reason: format!("event `{}` is missing string detail `{field}`", entry.event),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_rfc3339;
    use serde_json::json;
    use time::Duration as TimeDuration;

    fn ledger() -> (tempfile::TempDir, Ledger) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("audit");
        fs::create_dir_all(&path).unwrap();
        (directory, Ledger::new(path))
    }

    #[test]
    fn ledger_is_hash_chained_and_detects_tampering() {
        let (_directory, ledger) = ledger();
        ledger
            .append("lab-a", "engagement.created", "operator", json!({"x": 1}))
            .unwrap();
        ledger
            .append("lab-a", "engagement.accepted", "operator", json!({"x": 2}))
            .unwrap();
        let status = ledger.verify().unwrap();
        assert_eq!(status.entries, 2);
        assert!(status.head.is_some());

        let text = fs::read_to_string(ledger.path()).unwrap();
        let tampered = text.replace("\"x\":2", "\"x\":3");
        fs::write(ledger.path(), tampered).unwrap();
        assert!(matches!(
            ledger.verify(),
            Err(EngagementError::LedgerInvalid { index: 1, .. })
        ));
        assert!(
            ledger
                .append("lab-a", "action.allowed", "operator", json!({}))
                .is_err()
        );
    }

    #[test]
    fn approvals_are_single_use_and_revokeable() {
        let (_directory, ledger) = ledger();
        let expires = format_rfc3339(OffsetDateTime::now_utc() + TimeDuration::minutes(15));
        ledger
            .append(
                "lab-a",
                "approval.granted",
                "operator",
                json!({
                    "token": "token-1",
                    "kind": "validate",
                    "target": "https://lab.example.com",
                    "method": "GET",
                    "expires_at": expires,
                }),
            )
            .unwrap();
        let approval = ledger.find_approval("token-1").unwrap().unwrap();
        assert_eq!(approval.kind, ActionKind::Validate);
        assert!(!approval.used);

        ledger
            .append(
                "lab-a",
                "approval.used",
                "operator",
                json!({"token": "token-1"}),
            )
            .unwrap();
        assert!(ledger.find_approval("token-1").unwrap().unwrap().used);

        ledger
            .append(
                "lab-a",
                "approval.granted",
                "operator",
                json!({
                    "token": "token-2",
                    "kind": "intrusive",
                    "target": "10.10.0.5",
                    "method": null,
                    "expires_at": expires,
                }),
            )
            .unwrap();
        ledger
            .append(
                "lab-a",
                "approval.revoked",
                "operator",
                json!({"token": "token-2"}),
            )
            .unwrap();
        assert!(ledger.find_approval("token-2").unwrap().unwrap().revoked);
    }

    #[test]
    fn approval_timestamps_are_validated() {
        let (_directory, ledger) = ledger();
        ledger
            .append(
                "lab-a",
                "approval.granted",
                "operator",
                json!({
                    "token": "token-1",
                    "kind": "validate",
                    "target": "lab.example.com",
                    "method": null,
                    "expires_at": "tomorrow",
                }),
            )
            .unwrap();
        assert!(ledger.approvals().is_err());
        let _ = parse_rfc3339("2026-01-01T00:00:00Z").unwrap();
    }
}
