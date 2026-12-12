//! Workspace-local engagement storage and audit ledger access.
//!
//! State lives under `<workspace>/.ohmyhack/`. Every directory and file is
//! created with owner-only permissions on Unix, symlinked state paths are
//! refused, and writes are atomic.

use crate::{Engagement, EngagementError, EngagementSummary, ledger::Ledger, model::validate_id};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// Handle to one workspace's engagement state.
#[derive(Debug, Clone)]
pub struct EngagementStore {
    workspace: PathBuf,
}

impl EngagementStore {
    /// Binds to an existing workspace directory.
    pub fn new(workspace: impl AsRef<Path>) -> Result<Self, EngagementError> {
        let workspace = workspace.as_ref().canonicalize()?;
        if !workspace.is_dir() {
            return Err(EngagementError::Storage(format!(
                "workspace is not a directory: {}",
                workspace.display()
            )));
        }
        Ok(Self { workspace })
    }

    /// Workspace root.
    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// `.ohmyhack` state directory.
    #[must_use]
    pub fn state_dir(&self) -> PathBuf {
        self.workspace.join(".ohmyhack")
    }

    /// Engagement definition directory.
    #[must_use]
    pub fn engagement_dir(&self) -> PathBuf {
        self.state_dir().join("engagements")
    }

    /// Audit ledger directory.
    #[must_use]
    pub fn audit_dir(&self) -> PathBuf {
        self.state_dir().join("audit")
    }

    /// Resolves the definition path for an engagement id.
    pub fn path_for(&self, id: &str) -> Result<PathBuf, EngagementError> {
        validate_id(id)?;
        Ok(self.engagement_dir().join(format!("{id}.toml")))
    }

    /// Creates a new engagement file. Refuses to overwrite unless `force`.
    pub fn save(&self, engagement: &Engagement, force: bool) -> Result<PathBuf, EngagementError> {
        engagement.validate()?;
        let directory = self.ensure_engagement_dir()?;
        let path = directory.join(format!("{}.toml", engagement.id));
        refuse_symlink(&path)?;
        if path.exists() && !force {
            return Err(EngagementError::Exists(engagement.id.clone()));
        }
        let text = toml::to_string_pretty(engagement)
            .map_err(|error| EngagementError::Serialization(error.to_string()))?;
        atomic_write(&path, text.as_bytes())?;
        Ok(path)
    }

    /// Replaces an existing engagement file atomically.
    pub fn update(&self, engagement: &Engagement) -> Result<(), EngagementError> {
        engagement.validate()?;
        let path = self.path_for(&engagement.id)?;
        if !path.exists() {
            return Err(EngagementError::NotFound(engagement.id.clone()));
        }
        refuse_symlink(&path)?;
        let text = toml::to_string_pretty(engagement)
            .map_err(|error| EngagementError::Serialization(error.to_string()))?;
        atomic_write(&path, text.as_bytes())
    }

    /// Loads and validates one engagement.
    pub fn load(&self, id: &str) -> Result<Engagement, EngagementError> {
        let path = self.path_for(id)?;
        if !path.exists() {
            return Err(EngagementError::NotFound(id.to_owned()));
        }
        refuse_symlink(&path)?;
        let text = fs::read_to_string(&path)?;
        let engagement: Engagement = toml::from_str(&text).map_err(|error| {
            EngagementError::Serialization(format!("{}: {error}", path.display()))
        })?;
        engagement.validate()?;
        Ok(engagement)
    }

    /// Lists every valid engagement definition, sorted by id.
    pub fn list(&self) -> Result<Vec<EngagementSummary>, EngagementError> {
        let directory = self.engagement_dir();
        if !directory.exists() {
            return Ok(Vec::new());
        }
        refuse_symlink(&directory)?;
        let mut engagements = Vec::new();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| {
                EngagementError::Storage("engagement file name is not valid UTF-8".into())
            })?;
            if name.starts_with('.') || !name.ends_with(".toml") {
                continue;
            }
            let id = name.trim_end_matches(".toml");
            engagements.push(self.load(id)?.summary());
        }
        engagements.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(engagements)
    }

    /// Opens the append-only audit ledger for this workspace.
    pub fn ledger(&self) -> Result<Ledger, EngagementError> {
        let directory = self.ensure_audit_dir()?;
        Ok(Ledger::new(directory))
    }

    fn ensure_engagement_dir(&self) -> Result<PathBuf, EngagementError> {
        self.ensure_state_dir()?;
        let directory = self.engagement_dir();
        ensure_directory(&directory)?;
        Ok(directory)
    }

    fn ensure_audit_dir(&self) -> Result<PathBuf, EngagementError> {
        self.ensure_state_dir()?;
        let directory = self.audit_dir();
        ensure_directory(&directory)?;
        Ok(directory)
    }

    fn ensure_state_dir(&self) -> Result<(), EngagementError> {
        ensure_directory(&self.state_dir())
    }
}

fn ensure_directory(path: &Path) -> Result<(), EngagementError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(EngagementError::Storage(format!(
                    "refusing symlinked state path: {}",
                    path.display()
                )));
            }
            if !metadata.is_dir() {
                return Err(EngagementError::Storage(format!(
                    "state path is not a directory: {}",
                    path.display()
                )));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(path)?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn refuse_symlink(path: &Path) -> Result<(), EngagementError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(EngagementError::Storage(
            format!("refusing to use symlinked state file: {}", path.display()),
        )),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), EngagementError> {
    let parent = path
        .parent()
        .ok_or_else(|| EngagementError::Storage("state file has no parent directory".into()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| EngagementError::Storage("state file name is not valid UTF-8".into()))?;
    let temporary = parent.join(format!(".{name}.tmp-{}", Uuid::new_v4()));

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        if let Ok(directory) = File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(EngagementError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionKind, SCHEMA_VERSION, Target, TargetKind, model::parse_rfc3339};

    fn engagement() -> Engagement {
        Engagement {
            schema: SCHEMA_VERSION,
            id: "lab-a".into(),
            name: "Lab A".into(),
            authorization_ref: "LAB-1".into(),
            operator: "operator".into(),
            not_before: parse_rfc3339("2026-01-01T00:00:00Z").unwrap(),
            not_after: parse_rfc3339("2026-01-02T00:00:00Z").unwrap(),
            allowed_actions: vec![ActionKind::Observe],
            targets: vec![Target::parse(TargetKind::Domain, "lab.example.com").unwrap()],
            exclusions: Vec::new(),
            data_handling: "Isolated lab only.".into(),
            stop_criteria: "Stop on unexpected traffic.".into(),
            emergency_contact: "lab@example.com".into(),
            acceptance: None,
        }
    }

    #[test]
    fn store_round_trip_and_duplicate_guard() {
        let directory = tempfile::tempdir().unwrap();
        let store = EngagementStore::new(directory.path()).unwrap();
        let engagement = engagement();
        store.save(&engagement, false).unwrap();
        assert!(store.save(&engagement, false).is_err());
        let loaded = store.load("lab-a").unwrap();
        assert_eq!(loaded.name, "Lab A");
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn store_rejects_path_traversal_ids() {
        let directory = tempfile::tempdir().unwrap();
        let store = EngagementStore::new(directory.path()).unwrap();
        assert!(store.path_for("../escape").is_err());
        assert!(store.path_for("UPPER").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn store_refuses_symlinked_engagement_file() {
        use std::os::unix::fs::symlink;
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let store = EngagementStore::new(directory.path()).unwrap();
        let directory_path = store.engagement_dir();
        fs::create_dir_all(&directory_path).unwrap();
        let outside_file = outside.path().join("outside.toml");
        fs::write(&outside_file, "schema = 1\n").unwrap();
        symlink(&outside_file, directory_path.join("lab-a.toml")).unwrap();
        assert!(store.load("lab-a").is_err());
    }
}
