//! Repository intelligence.
//!
//! Phase 0 provides discovery, `.gitignore`-aware scanning with hard caps,
//! language classification, manifest detection, and git metadata read directly
//! from `.git` (no subprocess). Tree-sitter symbols, call graphs, and semantic
//! retrieval are Phase 2+ and are represented by explicit placeholder traits.

pub mod discovery;
pub mod error;
pub mod git;
pub mod ignore;
pub mod index;
pub mod languages;
pub mod manifests;
pub mod scanner;
pub mod symbols;

pub use discovery::WorkspaceRoot;
pub use error::WorkspaceError;
pub use git::GitMetadata;
pub use index::WorkspaceIndex;
pub use languages::{FileKind, detect_language};
pub use manifests::{ManifestInfo, ManifestKind};
pub use scanner::{FileEntry, ScanOptions, WorkspaceSnapshot, scan};
pub use symbols::{NoopSymbolIndex, Symbol, SymbolIndex, SymbolKind};
