//! Tool implementations and registry.
//!
//! Phase 0 implements three read-only tools (`read_file`, `list_directory`,
//! `inspect_project`). The remaining built-in definitions are registered as
//! explicit stubs that fail with [`ToolError::NotImplemented`]; they never
//! pretend to succeed.
//!
//! The registry validates argument shape and enforces timeouts/cancellation, but
//! it does **not** grant permissions. Authorization is the policy engine's job
//! and must happen before `execute`.

pub mod builtins;
pub mod context;
pub mod error;
pub mod registry;
pub mod traits;

pub use builtins::McpCallTool;
pub use builtins::builtin_registry;
pub use context::{McpRouter, ToolContext};
pub use error::ToolError;
pub use registry::{RegistryError, ToolExecution, ToolInfo, ToolRegistry, validate_arguments};
pub use traits::Tool;
