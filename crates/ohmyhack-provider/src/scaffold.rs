//! Scaffold adapter for providers whose HTTP transport lands in Phase 1.

use crate::error::ProviderError;
use crate::traits::LlmProvider;
use crate::types::{CompletionRequest, CompletionResponse, CompletionStream, ModelInfo};
use async_trait::async_trait;
use ohmyhack_core::config::ProviderKind;

/// A provider known to the configuration layer but not yet transport-wired.
///
/// It deliberately fails closed: no request leaves the process, so a user
/// cannot accidentally believe a cloud call happened.
pub struct ScaffoldProvider {
    id: String,
    kind: ProviderKind,
    base_url: Option<String>,
    api_key: Option<String>,
    default_model: String,
}

impl std::fmt::Debug for ScaffoldProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScaffoldProvider")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key_present", &self.api_key.is_some())
            .field("default_model", &self.default_model)
            .finish()
    }
}

impl ScaffoldProvider {
    /// Builds a scaffold provider, validating the base URL shape.
    pub fn new(
        id: impl Into<String>,
        kind: ProviderKind,
        base_url: Option<String>,
        api_key: Option<String>,
        default_model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(ProviderError::Other("provider id must not be empty".into()));
        }
        if let Some(url) = base_url.as_deref()
            && !(url.starts_with("http://") || url.starts_with("https://"))
        {
            return Err(ProviderError::Other(format!(
                "provider `{id}` base_url must start with http:// or https://"
            )));
        }
        Ok(Self {
            id,
            kind,
            base_url,
            api_key,
            default_model: default_model.into(),
        })
    }

    /// Configured base URL, if any.
    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        self.base_url.as_deref()
    }

    /// Whether an API key was supplied (never returns the key itself).
    #[must_use]
    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    fn not_implemented(&self) -> ProviderError {
        ProviderError::not_implemented(
            &self.id,
            "HTTP transport is scheduled for Phase 1; use the mock provider for tests",
        )
    }
}

#[async_trait]
impl LlmProvider for ScaffoldProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    async fn complete(
        &self,
        _request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError> {
        Err(self.not_implemented())
    }

    async fn stream(&self, _request: CompletionRequest) -> Result<CompletionStream, ProviderError> {
        Err(self.not_implemented())
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        Ok(vec![ModelInfo {
            id: self.default_model.clone(),
            display_name: self.default_model.clone(),
            context_window: None,
            supports_tools: true,
            supports_streaming: true,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_base_url_is_rejected() {
        let error = ScaffoldProvider::new(
            "custom",
            ProviderKind::OpenAiCompatible,
            Some("ftp://example.com".into()),
            None,
            "model",
        )
        .unwrap_err();
        assert!(error.to_string().contains("base_url"));
    }

    #[test]
    fn debug_does_not_leak_api_key() {
        let provider = ScaffoldProvider::new(
            "custom",
            ProviderKind::OpenAiCompatible,
            Some("http://127.0.0.1:8080".into()),
            Some("super-secret".into()),
            "model",
        )
        .unwrap();
        let rendered = format!("{provider:?}");
        assert!(!rendered.contains("super-secret"));
        assert!(rendered.contains("api_key_present: true"));
    }

    #[tokio::test]
    async fn completion_fails_closed() {
        let provider = ScaffoldProvider::new(
            "custom",
            ProviderKind::OpenAiCompatible,
            Some("http://127.0.0.1:8080".into()),
            None,
            "model",
        )
        .unwrap();
        let error = provider
            .complete(CompletionRequest::new("model", vec![]))
            .await
            .unwrap_err();
        assert!(matches!(error, ProviderError::NotImplemented { .. }));
    }
}
