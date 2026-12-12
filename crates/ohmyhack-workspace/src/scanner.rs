//! Bounded, `.gitignore`-aware repository scanning.

use crate::discovery::WorkspaceRoot;
use crate::error::WorkspaceError;
use crate::git::{self, GitMetadata};
use crate::ignore::skip_dir_set;
use crate::languages::{self, FileKind};
use crate::manifests::{self, ManifestInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

/// Hard caps applied to a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanOptions {
    pub max_files: usize,
    pub max_depth: usize,
    pub include_hidden: bool,
    pub skip_dirs: Vec<String>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            max_files: 10_000,
            max_depth: 24,
            include_hidden: false,
            skip_dirs: Vec::new(),
        }
    }
}

/// One scanned file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub language: Option<String>,
    pub kind: FileKind,
}

/// Result of scanning a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub root: PathBuf,
    pub files: Vec<FileEntry>,
    pub directories: usize,
    pub languages: BTreeMap<String, usize>,
    pub manifests: Vec<ManifestInfo>,
    pub git: GitMetadata,
    pub truncated: bool,
}

impl WorkspaceSnapshot {
    /// Compact textual summary suitable for context assembly.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "Repository: {}", self.root.display());
        if self.git.is_repository {
            let _ = writeln!(
                out,
                "Git: {}",
                self.git.branch.as_deref().unwrap_or("detached")
            );
        } else {
            let _ = writeln!(out, "Git: not a repository");
        }
        let _ = writeln!(
            out,
            "Scanned files: {}{}",
            self.files.len(),
            if self.truncated { " (truncated)" } else { "" }
        );

        if !self.languages.is_empty() {
            let languages = self
                .languages
                .iter()
                .map(|(language, count)| format!("{language}={count}"))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "Languages: {languages}");
        }
        if !self.manifests.is_empty() {
            let manifests = self
                .manifests
                .iter()
                .map(|manifest| format!("{} [{}]", manifest.path, manifest.kind.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "Manifests: {manifests}");
        }

        let source_files: Vec<&FileEntry> = self
            .files
            .iter()
            .filter(|file| matches!(file.kind, FileKind::Source | FileKind::Test))
            .take(60)
            .collect();
        if !source_files.is_empty() {
            let _ = writeln!(out, "Source files:");
            for file in source_files {
                let _ = writeln!(out, "  {}", file.path);
            }
        }
        out
    }

    /// Returns files whose path contains `needle`, case-insensitively.
    #[must_use]
    pub fn find_files(&self, needle: &str) -> Vec<&FileEntry> {
        let needle = needle.to_ascii_lowercase();
        self.files
            .iter()
            .filter(|file| file.path.to_ascii_lowercase().contains(&needle))
            .collect()
    }
}

/// Scans a workspace with ignore-aware walking and hard caps.
pub fn scan(
    root: &WorkspaceRoot,
    options: &ScanOptions,
) -> Result<WorkspaceSnapshot, WorkspaceError> {
    let skip = skip_dir_set(&options.skip_dirs);
    let filter_skip = skip.clone();
    let mut builder = ::ignore::WalkBuilder::new(root.path());
    builder
        .hidden(!options.include_hidden)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .ignore(true)
        .parents(false)
        .require_git(false)
        .follow_links(false)
        .max_depth(Some(options.max_depth.max(1)));
    builder.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let name = entry.file_name().to_string_lossy();
        !filter_skip.contains(name.as_ref())
    });

    let mut files = Vec::new();
    let mut directories = 0usize;
    let mut languages = BTreeMap::new();
    let mut manifests = Vec::new();
    let mut truncated = false;

    for result in builder.build() {
        let entry = result.map_err(|error| WorkspaceError::Scan {
            path: root.path().to_path_buf(),
            message: error.to_string(),
        })?;
        if entry.depth() == 0 {
            continue;
        }
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            directories += 1;
            continue;
        }
        if !file_type.is_file() {
            // Symlinks and special files are not followed.
            continue;
        }
        if files.len() >= options.max_files {
            truncated = true;
            break;
        }

        let path = entry.path();
        let relative = path
            .strip_prefix(root.path())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
        let language = languages::detect_language(path).map(str::to_owned);
        let kind = languages::classify(path);

        if let Some(language) = &language {
            *languages.entry(language.clone()).or_insert(0) += 1;
        }
        if let Some(manifest) = manifests::detect(path) {
            manifests.push(manifest);
        }

        files.push(FileEntry {
            path: relative,
            size,
            language,
            kind,
        });
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    manifests.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(WorkspaceSnapshot {
        root: root.path().to_path_buf(),
        files,
        directories,
        languages,
        manifests,
        git: git::inspect(root.path()),
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn fixture() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join("tests")).unwrap();
        std::fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();

        std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn x() {}").unwrap();
        std::fs::write(dir.path().join("tests/security.rs"), "#[test] fn t() {}").unwrap();
        std::fs::write(dir.path().join("README.md"), "# hi").unwrap();
        std::fs::write(dir.path().join("ignored.txt"), "ignored").unwrap();
        std::fs::write(dir.path().join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(dir.path().join("node_modules/pkg/index.js"), "x").unwrap();
        std::fs::write(dir.path().join(".hidden/secret.rs"), "x").unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        dir
    }

    #[test]
    fn respects_gitignore_and_skip_directories() {
        let dir = fixture();
        let root = WorkspaceRoot::open(dir.path()).unwrap();
        let snapshot = scan(&root, &ScanOptions::default()).unwrap();

        assert!(snapshot.files.iter().any(|file| file.path == "src/lib.rs"));
        assert!(
            snapshot
                .files
                .iter()
                .any(|file| file.path == "tests/security.rs")
        );
        assert!(!snapshot.files.iter().any(|file| file.path == "ignored.txt"));
        assert!(
            !snapshot
                .files
                .iter()
                .any(|file| file.path.contains("node_modules"))
        );
        assert!(
            !snapshot
                .files
                .iter()
                .any(|file| file.path.contains(".hidden"))
        );
        assert!(
            !snapshot
                .files
                .iter()
                .any(|file| file.path.starts_with(".git"))
        );
    }

    #[test]
    fn aggregates_languages_and_manifests() {
        let dir = fixture();
        let root = WorkspaceRoot::open(dir.path()).unwrap();
        let snapshot = scan(&root, &ScanOptions::default()).unwrap();

        assert_eq!(snapshot.languages.get("rust"), Some(&2));
        assert_eq!(snapshot.languages.get("markdown"), Some(&1));
        assert!(
            snapshot
                .manifests
                .iter()
                .any(|manifest| manifest.kind == crate::manifests::ManifestKind::Cargo)
        );
        assert!(snapshot.git.is_repository);
        assert_eq!(snapshot.git.branch.as_deref(), Some("main"));
    }

    #[test]
    fn caps_the_number_of_files() {
        let dir = fixture();
        let root = WorkspaceRoot::open(dir.path()).unwrap();
        let options = ScanOptions {
            max_files: 1,
            ..ScanOptions::default()
        };
        let snapshot = scan(&root, &options).unwrap();
        assert_eq!(snapshot.files.len(), 1);
        assert!(snapshot.truncated);
    }

    #[test]
    fn summary_is_bounded_and_informative() {
        let dir = fixture();
        let root = WorkspaceRoot::open(dir.path()).unwrap();
        let snapshot = scan(&root, &ScanOptions::default()).unwrap();
        let summary = snapshot.summary();
        assert!(summary.contains("Repository:"));
        assert!(summary.contains("rust=2"));
        assert!(summary.contains("Cargo.toml"));
        assert!(summary.len() < 8_192);
    }

    #[test]
    fn find_files_is_case_insensitive() {
        let dir = fixture();
        let root = WorkspaceRoot::open(dir.path()).unwrap();
        let snapshot = scan(&root, &ScanOptions::default()).unwrap();
        assert_eq!(snapshot.find_files("SECURITY").len(), 1);
    }
}
