//! Tool trait.

use crate::context::ToolContext;
use crate::error::ToolError;
use async_trait::async_trait;
use ohmyhack_core::{ToolDefinition, ToolOutput};
use serde_json::Value;

/// A tool implementation.
#[async_trait]
pub trait Tool: Send + Sync {
    /// Provider-visible definition, including permission requirements.
    fn definition(&self) -> ToolDefinition;

    /// Executes the tool with already-validated arguments.
    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError>;
}
