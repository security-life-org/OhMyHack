//! Deterministic mock provider for tests and local smoke runs.

use crate::error::ProviderError;
use crate::traits::LlmProvider;
use crate::types::{CompletionRequest, CompletionResponse, CompletionStream, ModelInfo};
use async_trait::async_trait;
use ohmyhack_core::config::ProviderKind;
use std::collections::VecDeque;
use std::sync::Mutex;

/// A provider that returns queued responses without network access.
#[derive(Debug)]
pub struct MockProvider {
    id: String,
    model: String,
    responses: Mutex<VecDeque<CompletionResponse>>,
}

impl MockProvider {
    /// Creates an empty mock provider.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            model: "mock-model".into(),
            responses: Mutex::new(VecDeque::new()),
        }
    }

    /// Overrides the default model name.
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    /// Queues a response.
    pub fn push_text(&self, text: impl Into<String>) {
        if let Ok(mut queue) = self.responses.lock() {
            queue.push_back(CompletionResponse::text(text));
        }
    }

    /// Queues a fully constructed response.
    pub fn push_response(&self, response: CompletionResponse) {
        if let Ok(mut queue) = self.responses.lock() {
            queue.push_back(response);
        }
    }

    /// Number of queued responses.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.responses.lock().map(|queue| queue.len()).unwrap_or(0)
    }
}

#[async_trait]
impl LlmProvider for MockProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenAiCompatible
    }

    fn default_model(&self) -> &str {
        &self.model
    }

    async fn complete(
        &self,
        _request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError> {
        let mut queue = self
            .responses
            .lock()
            .map_err(|_| ProviderError::Other("mock provider response queue is poisoned".into()))?;
        queue.pop_front().ok_or_else(|| {
            ProviderError::Other(format!(
                "mock provider `{}` has no queued responses",
                self.id
            ))
        })
    }

    async fn stream(&self, _request: CompletionRequest) -> Result<CompletionStream, ProviderError> {
        Err(ProviderError::not_implemented(
            &self.id,
            "mock streaming is not wired yet",
        ))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        Ok(vec![ModelInfo {
            id: self.model.clone(),
            display_name: "Mock Model".into(),
            context_window: Some(128_000),
            supports_tools: true,
            supports_streaming: false,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ResponseBlock;
    use ohmyhack_core::{Message, ToolCall, ToolCallId};

    #[tokio::test]
    async fn returns_queued_responses_in_order() {
        let provider = MockProvider::new("mock");
        provider.push_text("first");
        provider.push_text("second");

        let response = provider
            .complete(CompletionRequest::new(
                "mock-model",
                vec![Message::user("hi")],
            ))
            .await
            .unwrap();
        assert_eq!(response.text_content(), "first");

        let response = provider
            .complete(CompletionRequest::new(
                "mock-model",
                vec![Message::user("hi")],
            ))
            .await
            .unwrap();
        assert_eq!(response.text_content(), "second");
    }

    #[tokio::test]
    async fn empty_queue_returns_error() {
        let provider = MockProvider::new("mock");
        let error = provider
            .complete(CompletionRequest::new("mock-model", vec![]))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("no queued responses"));
    }

    #[tokio::test]
    async fn tool_calls_are_exposed() {
        let provider = MockProvider::new("mock");
        let call = ToolCall::new(
            ToolCallId::from("tc-1"),
            "read_file",
            serde_json::json!({"path": "README.md"}),
        );
        provider.push_response(CompletionResponse {
            content: vec![ResponseBlock::tool_use(call.clone())],
            finish_reason: crate::types::FinishReason::ToolUse,
            usage: None,
            provider_request_id: None,
            model: None,
        });
        let response = provider
            .complete(CompletionRequest::new("mock-model", vec![]))
            .await
            .unwrap();
        assert_eq!(response.tool_calls(), vec![call]);
    }
}
