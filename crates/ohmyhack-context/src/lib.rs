//! Context assembly.
//!
//! Phase 0 provides a priority-based token budget, recent-message compaction,
//! project instruction discovery, and a deterministic context package. It does
//! not load entire repositories: tool results and file contents enter the
//! conversation explicitly, where policy and output caps already applied.

pub mod assembler;
pub mod budget;
pub mod compactor;
pub mod conversation;
pub mod relevance;
pub mod repository;
pub mod retriever;

pub use assembler::{
    ContextAssembler, ContextInput, ContextPackage, ContextSection, ContextSource,
    DEFAULT_SYSTEM_PROMPT, ProjectInstructions, discover_project_instructions,
};
pub use budget::{ContextBudget, Priority};
pub use compactor::{CompactionResult, compact};
pub use conversation::ConversationHistory;
pub use relevance::score_path;
pub use repository::RepositoryContext;
pub use retriever::{ContextRetriever, NoopRetriever, RetrievedFile};
