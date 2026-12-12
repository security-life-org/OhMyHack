//! Provider abstraction and adapters.
//!
//! The agent runtime only ever sees [`LlmProvider`]. Provider-specific wire
//! formats, authentication, streaming, and tool-call quirks live in adapters.
//!
//! Anthropic supports non-streaming text completions. Other HTTP adapters
//! remain scaffolded.

pub mod anthropic;
pub mod breaker;
pub mod catalog;
pub mod gemini;
pub mod retry;
pub mod wire;

pub use anthropic::AnthropicProvider;
pub use breaker::CircuitBreaker;
pub use gemini::GeminiProvider;
pub use retry::RetryPolicy;
pub mod error;
pub mod mock;
pub mod openai_compat;
pub mod registry;
pub mod scaffold;
pub mod traits;
pub mod types;

pub use catalog::{AdapterInfo, adapter_info};
pub use error::ProviderError;
pub use mock::MockProvider;
pub use openai_compat::OpenAiCompatibleProvider;
pub use registry::{ProviderRegistry, RegistryError};
pub use scaffold::ScaffoldProvider;
pub use traits::LlmProvider;
pub use types::{
    CompletionRequest, CompletionResponse, CompletionStream, FinishReason, ModelInfo,
    ResponseBlock, StreamEvent,
};
