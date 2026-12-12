//! The provider trait every adapter implements.

use crate::error::ProviderError;
use crate::types::{CompletionRequest, CompletionResponse, CompletionStream, ModelInfo};
use async_trait::async_trait;
use ohmyhack_core::config::ProviderKind;

/// A model provider adapter.
///
/// Implementations must be stateless with respect to conversation state; all
/// messages are supplied per request. They may keep connection pools, but must
/// never mutate runtime policy or execute tools.
#[async_trait]
pub trait LlmProvider: Send + Sync + std::fmt::Debug {
    /// Stable identifier used in configuration and sessions.
    fn id(&self) -> &str;

    /// Provider family.
    fn kind(&self) -> ProviderKind;

    /// Model used when a request does not override it.
    fn default_model(&self) -> &str;

    /// Performs a non-streaming completion.
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError>;

    /// Opens a streaming completion.
    async fn stream(&self, request: CompletionRequest) -> Result<CompletionStream, ProviderError>;

    /// Lists models available from the provider.
    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError>;
}
