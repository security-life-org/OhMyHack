//! Anthropic Messages adapter with tool-use support.
//!
//! The adapter only maps normalized messages to the Messages API wire shape. It
//! never authorizes a tool call; the agent runtime and policy engine decide
//! whether a model-requested call may execute.

use crate::wire::{self};
use crate::{
    CompletionRequest, CompletionResponse, CompletionStream, FinishReason, LlmProvider, ModelInfo,
    ProviderError, ResponseBlock,
};
use async_trait::async_trait;
use ohmyhack_core::{ContentBlock, MessageRole, TokenUsage, ToolCall, ToolDefinition};
use ohmyhack_core::{ToolCallId, config::ProviderKind};
use reqwest::header::HeaderValue;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

/// Destination used by the Anthropic Messages adapter.
pub const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
/// Model discovery endpoint.
pub const MODELS_ENDPOINT: &str = "https://api.anthropic.com/v1/models";
const ANTHROPIC_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider {
    id: String,
    model: String,
    key: HeaderValue,
    client: reqwest::Client,
}

impl std::fmt::Debug for AnthropicProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicProvider")
            .field("id", &self.id)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl AnthropicProvider {
    pub fn new(
        id: &str,
        model: String,
        key: &str,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        let mut key = HeaderValue::from_str(key)
            .ok()
            .filter(|key| !key.as_bytes().iter().all(u8::is_ascii_whitespace))
            .ok_or_else(|| ProviderError::Authentication {
                provider: id.into(),
                message: "API key is empty or invalid".into(),
            })?;
        key.set_sensitive(true);
        let client = wire::client(timeout)?;
        Ok(Self {
            id: id.into(),
            model,
            key,
            client,
        })
    }

    fn invalid(&self, message: &str) -> ProviderError {
        ProviderError::InvalidResponse {
            provider: self.id.clone(),
            message: message.into(),
        }
    }

    fn request_body(&self, request: CompletionRequest) -> Value {
        let mut system = Vec::new();
        let mut messages: Vec<Value> = Vec::new();
        for message in request.messages {
            match message.role {
                MessageRole::System => {
                    let text = message.text();
                    if !text.trim().is_empty() {
                        system.push(text);
                    }
                }
                MessageRole::User | MessageRole::Tool | MessageRole::Assistant => {
                    let role = if message.role == MessageRole::Assistant {
                        "assistant"
                    } else {
                        "user"
                    };
                    let blocks = anthropic_blocks(&message);
                    if blocks.is_empty() {
                        continue;
                    }
                    // Merge consecutive same-role turns; the API rejects them.
                    if messages
                        .last()
                        .and_then(|last| last["role"].as_str())
                        .is_some_and(|last| last == role)
                    {
                        let last = messages.last_mut().expect("checked above");
                        last["content"]
                            .as_array_mut()
                            .expect("content is an array")
                            .extend(blocks);
                    } else {
                        messages.push(json!({ "role": role, "content": blocks }));
                    }
                }
            }
        }
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens.unwrap_or(2048),
            "messages": messages,
        });
        if !system.is_empty() {
            body["system"] = Value::String(system.join("\n\n"));
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }
        if !request.tools.is_empty() {
            body["tools"] = Value::Array(
                request
                    .tools
                    .iter()
                    .map(anthropic_tool)
                    .collect::<Vec<Value>>(),
            );
        }
        body
    }

    fn parse(&self, value: Value) -> Result<CompletionResponse, ProviderError> {
        let reply: Reply = serde_json::from_value(value)
            .map_err(|_| self.invalid("expected a Messages API response"))?;
        let mut content = Vec::new();
        for block in reply.content {
            match block {
                AnthropicBlock::Text { text } => {
                    if !text.is_empty() {
                        content.push(ResponseBlock::text(text));
                    }
                }
                AnthropicBlock::ToolUse { id, name, input } => {
                    content.push(ResponseBlock::tool_use(ToolCall::new(
                        ToolCallId::from(id),
                        name,
                        input,
                    )));
                }
            }
        }
        if content.is_empty() {
            return Err(self.invalid("response contains no text or tool-use blocks"));
        }
        let has_tools = content
            .iter()
            .any(|block| matches!(block, ResponseBlock::ToolUse { .. }));
        let finish_reason = match reply.stop_reason.as_deref() {
            Some("end_turn") => FinishReason::EndTurn,
            Some("max_tokens") => FinishReason::MaxTokens,
            Some("stop_sequence") => FinishReason::StopSequence,
            Some("tool_use") => FinishReason::ToolUse,
            Some("refusal") => FinishReason::ContentFilter,
            Some(other) => FinishReason::Other(other.into()),
            None if has_tools => FinishReason::ToolUse,
            None => FinishReason::Other("unknown".into()),
        };
        Ok(CompletionResponse {
            content,
            finish_reason,
            usage: Some(reply.usage),
            provider_request_id: Some(reply.id),
            model: Some(reply.model),
        })
    }
}

fn anthropic_tool(definition: &ToolDefinition) -> Value {
    json!({
        "name": definition.name,
        "description": definition.description,
        "input_schema": definition.input_schema,
    })
}

fn anthropic_blocks(message: &ohmyhack_core::Message) -> Vec<Value> {
    let mut blocks = Vec::new();
    for block in &message.content {
        match block {
            ContentBlock::Text { text } => {
                if !text.is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
            }
            ContentBlock::Json { value } => {
                blocks.push(json!({"type": "text", "text": value.to_string()}));
            }
            ContentBlock::ToolUse { call } => {
                blocks.push(json!({
                    "type": "tool_use",
                    "id": call.id.as_str(),
                    "name": call.name,
                    "input": call.arguments,
                }));
            }
            ContentBlock::ToolResult {
                tool_call_id,
                content,
                is_error,
            } => {
                blocks.push(json!({
                    "type": "tool_result",
                    "tool_use_id": tool_call_id.as_str(),
                    "content": content,
                    "is_error": is_error,
                }));
            }
        }
    }
    blocks
}

#[derive(Deserialize)]
struct Reply {
    id: String,
    model: String,
    #[serde(default)]
    stop_reason: Option<String>,
    content: Vec<AnthropicBlock>,
    usage: TokenUsage,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnthropicBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default)]
        input: Value,
    },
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
    display_name: Option<String>,
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }
    fn default_model(&self) -> &str {
        &self.model
    }

    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError> {
        let response = self
            .client
            .post(ENDPOINT)
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&self.request_body(request))
            .send()
            .await
            .map_err(|error| wire::transport_error(&self.id, error))?;
        if let Some(error) = wire::status_error(&self.id, &response, "") {
            return Err(error);
        }
        let body = wire::read_capped_bytes(&self.id, response).await?;
        let value: Value =
            serde_json::from_slice(&body).map_err(|_| self.invalid("response is not JSON"))?;
        self.parse(value)
    }

    async fn stream(&self, _: CompletionRequest) -> Result<CompletionStream, ProviderError> {
        Err(ProviderError::not_implemented(
            &self.id,
            "streaming is not wired",
        ))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let response = self
            .client
            .get(MODELS_ENDPOINT)
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", ANTHROPIC_VERSION)
            .send()
            .await
            .map_err(|error| wire::transport_error(&self.id, error))?;
        if let Some(error) = wire::status_error(&self.id, &response, " while listing models") {
            return Err(error);
        }
        let body = wire::read_capped_bytes(&self.id, response).await?;
        let reply: ModelsReply =
            serde_json::from_slice(&body).map_err(|_| self.invalid("expected a model list"))?;
        if reply.data.is_empty() {
            return Err(self.invalid("model list is empty"));
        }
        let mut models: Vec<ModelInfo> = reply
            .data
            .into_iter()
            .map(|entry| {
                let mut info = ModelInfo::new(entry.id);
                if let Some(display) = entry.display_name {
                    info.display_name = display;
                }
                info.supports_tools = true;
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
    use ohmyhack_core::Message;

    fn provider() -> AnthropicProvider {
        AnthropicProvider::new(
            "anthropic",
            "test-model".into(),
            "key",
            Duration::from_secs(5),
        )
        .unwrap()
    }

    #[test]
    fn request_fixture_has_only_text_and_no_tools() {
        let body = provider().request_body(CompletionRequest::new(
            "test-model",
            vec![Message::user("hello")],
        ));
        assert_eq!(
            body,
            json!({"model":"test-model","max_tokens":2048,"messages":[{"role":"user","content":[{"type":"text","text":"hello"}]}]})
        );
    }

    #[test]
    fn system_prompt_moves_out_of_messages() {
        let body = provider().request_body(CompletionRequest::new(
            "test-model",
            vec![Message::system("you are terse"), Message::user("hi")],
        ));
        assert_eq!(body["system"], "you are terse");
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn tool_use_and_results_map_to_blocks() {
        let call = ToolCall::new(ToolCallId::from("tu-1"), "read_file", json!({"path": "a"}));
        let mut request = CompletionRequest::new(
            "test-model",
            vec![
                Message::user("read a"),
                ohmyhack_core::Message::new(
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
        let body = provider().request_body(request);
        assert_eq!(body["tools"][0]["name"], "read_file");
        assert_eq!(body["messages"][1]["content"][0]["type"], "tool_use");
        assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "tu-1");
    }

    #[test]
    fn response_fixture_preserves_text_usage_and_stop_reason() {
        let result = provider()
            .parse(json!({"id":"msg_test","model":"test-model","stop_reason":"max_tokens","content":[{"type":"text","text":"hello"}],"usage":{"input_tokens":4,"output_tokens":6}}))
            .unwrap();
        assert_eq!(result.text_content(), "hello");
        assert_eq!(result.finish_reason, FinishReason::MaxTokens);
        assert_eq!(result.usage.unwrap().total(), 10);
    }

    #[test]
    fn tool_use_response_is_parsed() {
        let result = provider()
            .parse(json!({
                "id": "msg_1",
                "model": "test-model",
                "stop_reason": "tool_use",
                "content": [
                    {"type": "text", "text": "checking"},
                    {"type": "tool_use", "id": "tu_1", "name": "read_file", "input": {"path": "a.txt"}}
                ],
                "usage": {"input_tokens": 1, "output_tokens": 2}
            }))
            .unwrap();
        assert_eq!(result.finish_reason, FinishReason::ToolUse);
        let calls = result.tool_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id.as_str(), "tu_1");
        assert_eq!(calls[0].arguments["path"], "a.txt");
    }
}
