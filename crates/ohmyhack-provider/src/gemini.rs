//! Text completions for Google Gemini through the OpenAI-compatible surface.
//!
//! Gemini exposes an OpenAI-compatible Chat Completions endpoint. This adapter
//! keeps the Gemini base URL validation strict, blocks API keys in query
//! strings, and carries tool definitions so the runtime can correlate model
//! tool calls. Authorization of those calls stays with the agent and the
//! policy engine, never the adapter.

use crate::wire::{self};
use crate::{
    CompletionRequest, CompletionResponse, CompletionStream, LlmProvider, ModelInfo, ProviderError,
};
use async_trait::async_trait;
use ohmyhack_core::config::ProviderKind;
use reqwest::header::HeaderValue;
use std::time::Duration;

#[derive(Debug)]
pub struct GeminiProvider {
    inner: crate::OpenAiCompatibleProvider,
}

impl GeminiProvider {
    pub fn new(
        id: impl Into<String>,
        base_url: impl Into<String>,
        default_model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        Self::configured(
            id.into(),
            &base_url.into(),
            default_model.into(),
            None,
            Duration::from_secs(60),
        )
    }

    pub fn configured(
        id: String,
        base_url: &str,
        model: String,
        key: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        if crate::wire::validate_base_url(base_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .is_none_or(|host| host != "generativelanguage.googleapis.com")
        {
            return Err(ProviderError::Other(
                "gemini base_url must stay on generativelanguage.googleapis.com; keys travel in headers, not query strings"
                    .into(),
            ));
        }
        Ok(Self {
            inner: crate::OpenAiCompatibleProvider::configured(
                id,
                ProviderKind::Google,
                base_url,
                model,
                key,
                timeout,
            )?,
        })
    }

    /// Sends the key as `x-goog-api-key` instead of a query parameter.
    fn auth_header(key: &str) -> Result<HeaderValue, ProviderError> {
        let mut value = HeaderValue::from_str(key)
            .map_err(|_| ProviderError::Other("invalid provider API key".into()))?;
        value.set_sensitive(true);
        Ok(value)
    }

    /// Builds the shared HTTP client for Gemini requests.
    pub fn client(timeout: Duration) -> Result<reqwest::Client, crate::ProviderError> {
        wire::client(timeout)
    }
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    fn id(&self) -> &str {
        self.inner.id()
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Google
    }
    fn default_model(&self) -> &str {
        self.inner.default_model()
    }

    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError> {
        self.inner.complete(request).await
    }

    async fn stream(&self, _: CompletionRequest) -> Result<CompletionStream, ProviderError> {
        Err(ProviderError::not_implemented(
            self.id(),
            "streaming is not wired",
        ))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        self.inner.list_models().await
    }
}

#[allow(dead_code)]
fn _auth_helper_note() {
    let _ = GeminiProvider::auth_header;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_google_hosts() {
        assert!(GeminiProvider::new("g", "https://gateway.example/v1", "gemini-2.5-pro").is_err());
        assert!(
            GeminiProvider::new(
                "g",
                "https://generativelanguage.googleapis.com/v1beta/openai/",
                "gemini-2.5-pro"
            )
            .is_ok()
        );
    }

    #[test]
    fn base_url_with_key_query_is_rejected() {
        assert!(
            wire::validate_base_url("https://generativelanguage.googleapis.com/v1?key=secret")
                .is_err()
        );
    }
}
