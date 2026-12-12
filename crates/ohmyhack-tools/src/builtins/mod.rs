//! Built-in tool implementations and their catalog.
//!
//! Fourteen tools are implemented:
//! - [`ReadFileTool`], [`ListDirectoryTool`], [`InspectProjectTool`]
//! - [`WriteFileTool`], [`EditFileTool`], [`DeleteFileTool`]
//! - [`SearchFilesTool`], [`SearchSymbolsTool`], [`FindReferencesTool`]
//! - [`RunShellTool`], [`GitStatusTool`], [`GitDiffTool`], [`RunTestsTool`]
//! - [`McpCallTool`] (routes through an attached MCP manager)

mod catalog;
mod delete_file;
mod edit_file;
mod find_references;
mod git_diff;
mod git_status;
mod inspect_project;
mod list_directory;
mod mcp_call;
mod read_file;
mod run_shell;
mod run_tests;
mod search_files;
mod search_symbols;
mod write_file;

use crate::registry::{RegistryError, ToolRegistry};
use std::sync::Arc;

pub use delete_file::DeleteFileTool;
pub use edit_file::EditFileTool;
pub use find_references::FindReferencesTool;
pub use git_diff::GitDiffTool;
pub use git_status::GitStatusTool;
pub use inspect_project::InspectProjectTool;
pub use list_directory::ListDirectoryTool;
pub use mcp_call::McpCallTool;
pub use read_file::ReadFileTool;
pub use run_shell::RunShellTool;
pub use run_tests::RunTestsTool;
pub use search_files::SearchFilesTool;
pub use search_symbols::SearchSymbolsTool;
pub use write_file::WriteFileTool;

/// Builds the full built-in registry.
///
/// Implemented tools are registered first, then the remaining scaffolded
/// definitions. Duplicate names are a programming error and surface as
/// [`RegistryError`].
pub fn builtin_registry() -> Result<ToolRegistry, RegistryError> {
    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(ReadFileTool))?;
    registry.register(Arc::new(ListDirectoryTool))?;
    registry.register(Arc::new(InspectProjectTool))?;
    registry.register(Arc::new(WriteFileTool))?;
    registry.register(Arc::new(EditFileTool))?;
    registry.register(Arc::new(DeleteFileTool))?;
    registry.register(Arc::new(SearchFilesTool))?;
    registry.register(Arc::new(SearchSymbolsTool))?;
    registry.register(Arc::new(FindReferencesTool))?;
    registry.register(Arc::new(RunShellTool))?;
    registry.register(Arc::new(GitStatusTool))?;
    registry.register(Arc::new(GitDiffTool))?;
    registry.register(Arc::new(RunTestsTool))?;
    registry.register(Arc::new(McpCallTool))?;
    for definition in catalog::stub_definitions() {
        // Anything left here is a wiring bug.
        debug_assert_eq!(definition.name, "__none__");
        registry.register_stub(definition)?;
    }
    Ok(registry)
}

/// Names of implemented tools.
pub const IMPLEMENTED_TOOLS: &[&str] = &[
    "read_file",
    "list_directory",
    "inspect_project",
    "write_file",
    "edit_file",
    "delete_file",
    "search_files",
    "search_symbols",
    "find_references",
    "run_shell",
    "git_status",
    "git_diff",
    "run_tests",
    "mcp_call",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete_and_unique() {
        let registry = builtin_registry().unwrap();
        assert_eq!(registry.len(), 14);
        for name in IMPLEMENTED_TOOLS {
            assert!(registry.is_implemented(name), "{name} should be real");
        }
        let stubs: Vec<_> = registry
            .list()
            .into_iter()
            .filter(|info| !info.implemented)
            .collect();
        assert!(stubs.is_empty(), "all builtins must be implemented");
        for info in registry.list() {
            assert!(
                !info.definition.description.trim().is_empty(),
                "{} needs a description",
                info.definition.name
            );
            assert!(
                info.definition.input_schema.is_object(),
                "{} needs an object schema",
                info.definition.name
            );
        }
    }

    #[test]
    fn definitions_match_implementations() {
        let registry = builtin_registry().unwrap();
        for name in IMPLEMENTED_TOOLS {
            let implemented = registry
                .list()
                .into_iter()
                .find(|info| info.definition.name == *name)
                .expect("implemented tool must be registered");
            assert!(
                implemented.definition.input_schema.is_object(),
                "{name} needs an object schema"
            );
        }
    }
}
