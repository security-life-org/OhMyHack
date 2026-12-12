//! Execution context handed to tools.

use ohmyhack_core::SessionId;
use ohmyhack_executor::FileSystem;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Runtime services available to a tool.
///
/// Tools never receive raw paths outside the workspace, a shell command string,
/// or an API key. They receive a bounded filesystem facade, an optional MCP
/// manager for `mcp_call` routing, and a cancellation token.
#[derive(Clone)]
pub struct ToolContext {
    pub session_id: SessionId,
    pub filesystem: Arc<FileSystem>,
    pub mcp: Option<Arc<dyn McpRouter>>,
    pub cancel: CancellationToken,
}

/// Routes an MCP call to the owning manager.
///
/// The concrete `McpManager` lives in `ohmyhack-mcp`; this trait keeps the
/// dependency direction toward `ohmyhack-tools` without a hard crate edge.
#[async_trait::async_trait]
pub trait McpRouter: Send + Sync + std::fmt::Debug {
    async fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: serde_json::Value,
    ) -> Result<ohmyhack_core::ToolOutput, String>;
}

impl std::fmt::Debug for ToolContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolContext")
            .field("session_id", &self.session_id)
            .field("workspace", &self.filesystem.boundary().root())
            .field("has_mcp", &self.mcp.is_some())
            .field("cancelled", &self.cancel.is_cancelled())
            .finish()
    }
}

impl ToolContext {
    /// Builds a context for a session and workspace filesystem.
    #[must_use]
    pub fn new(
        session_id: SessionId,
        filesystem: Arc<FileSystem>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            session_id,
            filesystem,
            mcp: None,
            cancel,
        }
    }

    /// Attaches an MCP router for `mcp_call`.
    #[must_use]
    pub fn with_mcp(mut self, router: Arc<dyn McpRouter>) -> Self {
        self.mcp = Some(router);
        self
    }

    /// MCP router in use, if any.
    #[must_use]
    pub fn mcp(&self) -> Option<&Arc<dyn McpRouter>> {
        self.mcp.as_ref()
    }

    /// Workspace root in use.
    #[must_use]
    pub fn workspace_root(&self) -> &std::path::Path {
        self.filesystem.boundary().root()
    }
}
