//! Text and tool-call completions for OpenAI and compatible gateways.
//!
//! Supports `openai`, `openai_compatible`, `ollama`, and `vllm` families because
//! they share the Chat Completions wire format. Requests may carry tool
//! definitions; the adapter only maps them to the wire shape. Authorization of a
//! model-requested tool call is decided by the agent runtime and the policy
//! engine, never here.

use crate::wire::{self};
use crate::{
    CompletionRequest, CompletionResponse, CompletionStream, FinishReason, LlmProvider, ModelInfo,
    ProviderError, ResponseBlock,
};
use async_trait::async_trait;
use ohmyhack_core::{
    ContentBlock, Message, MessageRole, TokenUsage, ToolCall, config::ProviderKind,
};
use ohmyhack_core::{ToolCallId, ToolDefinition};
use reqwest::header::HeaderValue;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug)]
pub struct OpenAiCompatibleProvider {
    id: String,
    kind: ProviderKind,
    model: String,
    base: reqwest::Url,
    endpoint: reqwest::Url,
    models_endpoint: reqwest::Url,
    auth: Option<HeaderValue>,
    client: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        id: impl Into<String>,
        base_url: impl Into<String>,
        default_model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        Self::configured(
            id.into(),
            ProviderKind::OpenAiCompatible,
            &base_url.into(),
            default_model.into(),
            None,
            Duration::from_secs(60),
        )
    }

    pub fn for_ollama(
        id: impl Into<String>,
        base_url: impl Into<String>,
        default_model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        Self::configured(
            id.into(),
            ProviderKind::Ollama,
            &base_url.into(),
            default_model.into(),
            None,
            Duration::from_secs(60),
        )
    }

    pub fn configured(
        id: String,
        kind: ProviderKind,
        base_url: &str,
        model: String,
        key: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        let base = wire::validate_base_url(base_url)?;
        if kind == ProviderKind::OpenAi
            && (base.scheme() != "https"
                || base.host_str() != Some("api.openai.com")
                || base.port().is_some())
        {
            return Err(ProviderError::Other(
                "use kind = openai_compatible and a dedicated API key for a custom host".into(),
            ));
        }
        let prefix = if kind == ProviderKind::Ollama && base.path().is_empty() {
            "/v1"
        } else {
            ""
        };
        let fallback = if prefix.is_empty() { "/v1" } else { prefix };
        let endpoint = wire::endpoint(&base, fallback, "/chat/completions")?;
        let models_endpoint = wire::endpoint(&base, fallback, "/models")?;
        let auth = key
            .map(|key| {
                let mut value = HeaderValue::from_str(&format!("Bearer {key}"))
                    .map_err(|_| ProviderError::Other("invalid provider API key".into()))?;
                value.set_sensitive(true);
                Ok::<_, ProviderError>(value)
            })
            .transpose()?;
        let client = wire::client(timeout)?;
        Ok(Self {
            id,
            kind,
            model,
            base,
            endpoint,
            models_endpoint,
            auth,
            client,
        })
    }

    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        Some(self.base.as_str())
    }

    /// Validated destination used for text completions.
    pub fn completion_endpoint(&self) -> &str {
        self.endpoint.as_str()
    }

    /// Validated destination used for model discovery.
    pub fn models_endpoint(&self) -> &str {
        self.models_endpoint.as_str()
    }

    fn invalid(&self) -> ProviderError {
        ProviderError::InvalidResponse {
            provider: self.id.clone(),
            message: "expected a bounded Chat Completions response".into(),
        }
    }

    fn auth_request(&self, url: &reqwest::Url) -> reqwest::RequestBuilder {
        let builder = self.client.post(url.clone());
        match &self.auth {
            Some(auth) => builder.header(reqwest::header::AUTHORIZATION, auth.clone()),
            None => builder,
        }
    }

    fn parse(&self, value: Value) -> Result<CompletionResponse, ProviderError> {
        let choice = &value["choices"][0];
        let message = &choice["message"];
        if message.is_null() {
            return Err(self.invalid());
        }
        let mut content = Vec::new();
        if let Some(text) = message["content"].as_str()
            && !text.is_empty()
        {
            content.push(ResponseBlock::text(text));
        }
        if let Some(calls) = message["tool_calls"].as_array() {
            for (index, call) in calls.iter().enumerate() {
                let name = call["function"]["name"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| self.invalid())?;
                let arguments = parse_arguments(&call["function"]["arguments"])?;
                let id = call["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .map_or_else(|| format!("call_{index}"), str::to_owned);
                content.push(ResponseBlock::tool_use(ToolCall::new(
                    ToolCallId::from(id),
                    name,
                    arguments,
                )));
            }
        }
        if content.is_empty() {
            return Err(self.invalid());
        }
        let finish_reason = match choice["finish_reason"].as_str() {
            Some("stop") => FinishReason::EndTurn,
            Some("length") => FinishReason::MaxTokens,
            Some("tool_calls" | "function_call") => FinishReason::ToolUse,
            Some("content_filter") => FinishReason::ContentFilter,
            Some(other) => FinishReason::Other(other.into()),
            None if content
                .iter()
                .any(|block| matches!(block, ResponseBlock::ToolUse { .. })) =>
            {
                FinishReason::ToolUse
            }
            None => return Err(self.invalid()),
        };
        let usage = value["usage"]["prompt_tokens"]
            .as_u64()
            .zip(value["usage"]["completion_tokens"].as_u64())
            .map(|(input_tokens, output_tokens)| TokenUsage {
                input_tokens,
                output_tokens,
            });
        Ok(CompletionResponse {
            content,
            finish_reason,
            usage,
            provider_request_id: value["id"].as_str().map(str::to_owned),
            model: value["model"].as_str().map(str::to_owned),
        })
    }

    fn request_body(&self, request: CompletionRequest) -> Value {
        let messages = request
            .messages
            .iter()
            .flat_map(wire_messages)
            .collect::<Vec<_>>();
        let mut body = json!({"model": request.model, "messages": messages, "stream": false});
        let token_field = if self.kind == ProviderKind::OpenAi {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        body[token_field] = json!(request.max_tokens.unwrap_or(2048));
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }
        if !request.tools.is_empty() {
            body["tools"] = Value::Array(
                request
                    .tools
                    .iter()
                    .map(tool_definition)
                    .collect::<Vec<Value>>(),
            );
            body["tool_choice"] = json!("auto");
        }
        body
    }
}

fn parse_arguments(raw: &Value) -> Result<Value, ProviderError> {
    match raw {
        Value::Null => Ok(json!({})),
        Value::String(text) if text.trim().is_empty() => Ok(json!({})),
        Value::String(text) => {
            serde_json::from_str(text).map_err(|_| ProviderError::InvalidResponse {
                provider: "tool_call".into(),
                message: "tool call arguments are not valid JSON".into(),
            })
        }
        Value::Object(_) => Ok(raw.clone()),
        _ => Err(ProviderError::InvalidResponse {
            provider: "tool_call".into(),
            message: "tool call arguments must be JSON".into(),
        }),
    }
}

fn tool_definition(definition: &ToolDefinition) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": definition.name,
            "description": definition.description,
            "parameters": definition.input_schema,
        }
    })
}

/// Flattens one normalized message into one or more wire messages.
///
/// OpenAI models tool results as separate `role = "tool"` messages, one per call.
fn wire_messages(message: &Message) -> Vec<Value> {
    match message.role {
        MessageRole::Tool => message
            .content
            .iter()
            .map(|block| match block {
                ContentBlock::ToolResult {
                    tool_call_id,
                    content,
                    is_error,
                } => json!({
                    "role": "tool",
                    "tool_call_id": tool_call_id.as_str(),
                    "content": if *is_error { format!("ERROR: {content}") } else { content.clone() },
                }),
                _ => json!({
                    "role": "tool",
                    "tool_call_id": "",
                    "content": block.as_text().unwrap_or_default(),
                }),
            })
            .collect(),
        MessageRole::Assistant => {
            let mut text = String::new();
            let mut calls = Vec::new();
            for block in &message.content {
                match block {
                    ContentBlock::Text { text: t } => {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(t);
                    }
                    ContentBlock::ToolUse { call } => calls.push(json!({
                        "id": call.id.as_str(),
                        "type": "function",
                        "function": {
                            "name": call.name,
                            "arguments": call.arguments.to_string(),
                        }
                    })),
                    ContentBlock::Json { value } => {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&value.to_string());
                    }
                    ContentBlock::ToolResult { .. } => {}
                }
            }
            let mut wire = json!({"role": "assistant", "content": text});
            if !calls.is_empty() {
                wire["tool_calls"] = Value::Array(calls);
                if text.is_empty() {
                    wire["content"] = Value::Null;
                }
            }
            vec![wire]
        }
        role => vec![json!({
            "role": role.as_str(),
            "content": message.text(),
        })],
    }
}

#[derive(Deserialize)]
struct ModelsReply {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
    #[serde(default)]
    owned_by: Option<String>,
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> ProviderKind {
        self.kind
    }
    fn default_model(&self) -> &str {
        &self.model
    }

    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError> {
        let body = self.request_body(request);
        let response = self
            .auth_request(&self.endpoint)
            .json(&body)
            .send()
            .await
            .map_err(|error| wire::transport_error(&self.id, error))?;
        if let Some(error) = wire::status_error(&self.id, &response, "") {
            return Err(match error {
                ProviderError::ModelNotFound { provider, .. } => ProviderError::ModelNotFound {
                    provider,
                    model: self.model.clone(),
                },
                other => other,
            });
        }
        let bytes = wire::read_capped_bytes(&self.id, response).await?;
        self.parse(serde_json::from_slice(&bytes).map_err(|_| self.invalid())?)
    }

    async fn stream(&self, _: CompletionRequest) -> Result<CompletionStream, ProviderError> {
        Err(ProviderError::not_implemented(
            &self.id,
            "streaming is not wired",
        ))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let mut builder = self.client.get(self.models_endpoint.clone());
        if let Some(auth) = &self.auth {
            builder = builder.header(reqwest::header::AUTHORIZATION, auth.clone());
        }
        let response = builder
            .send()
            .await
            .map_err(|error| wire::transport_error(&self.id, error))?;
        if let Some(error) = wire::status_error(&self.id, &response, " while listing models") {
            return Err(error);
        }
        let bytes = wire::read_capped_bytes(&self.id, response).await?;
        let reply: ModelsReply = serde_json::from_slice(&bytes).map_err(|_| self.invalid())?;
        if reply.data.is_empty() {
            return Err(self.invalid());
        }
        let mut models: Vec<ModelInfo> = reply
            .data
            .into_iter()
            .map(|entry| {
                let mut info = ModelInfo::new(entry.id);
                info.supports_tools = true;
                if let Some(owner) = entry.owned_by {
                    info.display_name = owner;
                }
                info
            })
            .collect();
        models.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn endpoint_and_response_mapping() {
        let local =
            OpenAiCompatibleProvider::for_ollama("local", "http://127.0.0.1:11434", "model")
                .unwrap();
        assert_eq!(
            local.endpoint.as_str(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        let custom =
            OpenAiCompatibleProvider::new("custom", "https://gateway.example/api/v1/", "model")
                .unwrap();
        assert_eq!(custom.endpoint.path(), "/api/v1/chat/completions");
        assert_eq!(custom.models_endpoint.path(), "/api/v1/models");
        let result = custom.parse(json!({"choices":[{"message":{"content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":2}})).unwrap();
        assert_eq!(result.text_content(), "hello");
        assert_eq!(result.usage.unwrap().total(), 3);
        assert!(OpenAiCompatibleProvider::new("x", "http://gateway.example/v1", "m").is_err());
        assert!(
            OpenAiCompatibleProvider::new("x", "https://gateway.example/v1?key=secret", "m")
                .is_err()
        );
    }

    #[test]
    fn tool_calls_are_parsed_from_json_strings() {
        let provider = OpenAiCompatibleProvider::new("t", "https://gw.example/v1", "m").unwrap();
        let response = provider
            .parse(json!({
                "choices": [{
                    "message": {
                        "content": null,
                        "tool_calls": [
                            {"id": "call_1", "type": "function", "function": {"name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}},
                            {"id": "call_2", "type": "function", "function": {"name": "list_directory", "arguments": {}}}
                        ]
                    },
                    "finish_reason": "tool_calls"
                }]
            }))
            .unwrap();
        assert_eq!(response.finish_reason, FinishReason::ToolUse);
        let calls = response.tool_calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].arguments["path"], "a.txt");
        assert_eq!(calls[1].arguments, json!({}));
    }

    #[test]
    fn invalid_tool_arguments_are_rejected() {
        let provider = OpenAiCompatibleProvider::new("t", "https://gw.example/v1", "m").unwrap();
        assert!(
            provider
                .parse(json!({
                    "choices": [{"message": {"tool_calls": [{"id": "1", "function": {"name": "x", "arguments": "{not json"}}]}, "finish_reason": "tool_calls"}]
                }))
                .is_err()
        );
    }

    #[test]
    fn request_body_carries_tools_and_tool_results() {
        let provider = OpenAiCompatibleProvider::new("t", "https://gw.example/v1", "m").unwrap();
        let call = ToolCall::new(
            ToolCallId::from("call_1"),
            "read_file",
            json!({"path": "a"}),
        );
        let mut request = CompletionRequest::new(
            "m",
            vec![
                Message::user("read a"),
                Message::new(
                    MessageRole::Assistant,
                    vec![ContentBlock::ToolUse { call: call.clone() }],
                ),
                Message::tool_result(call.id.clone(), "contents", false),
            ],
        );
        request.tools = vec![ToolDefinition::new(
            "read_file",
            "Read",
            json!({"type": "object"}),
            ohmyhack_core::ToolCategory::Filesystem,
        )];
        let body = provider.request_body(request);
        assert_eq!(body["tools"][0]["function"]["name"], "read_file");
        assert_eq!(body["messages"][1]["tool_calls"][0]["id"], "call_1");
        assert!(body["messages"][1]["content"].is_null());
        assert_eq!(body["messages"][2]["role"], "tool");
        assert_eq!(body["messages"][2]["tool_call_id"], "call_1");
    }

    #[test]
    fn model_listing_parses_and_sorts() {
        let reply: ModelsReply = serde_json::from_value(json!({
            "data": [{"id": "zeta"}, {"id": "alpha", "owned_by": "org"}]
        }))
        .unwrap();
        let ids: Vec<String> = reply.data.into_iter().map(|entry| entry.id).collect();
        assert_eq!(ids, ["zeta", "alpha"]);
    }
}
