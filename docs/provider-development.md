# Provider development

## Contract and types

Implement [`LlmProvider`](../crates/ohmyhack-provider/src/traits.rs): provide a stable `id`, provider `kind` and `default_model`, along with async `complete`, `stream` and `list_models` methods. `ProviderRegistry` rejects empty or duplicate IDs. Adapters can reuse transport resources, but requests supply all conversation state. Providers must not mutate policy or execute tools.

Map [`CompletionRequest`, `CompletionResponse` and `StreamEvent`](../crates/ohmyhack-provider/src/types.rs) to and from the provider's wire format. Preserve ordered content blocks, finish reasons, tool-call IDs and usage when the upstream API supplies them. A tool call in a response is data for the runtime, not permission to act.

## Errors and streaming

Normalize upstream errors to [`ProviderError`](../crates/ohmyhack-provider/src/error.rs). Keep authentication, throttling, transport and malformed responses distinguishable. Check how the runtime classifies retryable errors before introducing new mappings. Do not retry permanent failures or return a successful empty response when parsing fails.

Use `CompletionStream` for streaming responses. Distinguish successfully completed streams from transport errors and incomplete responses. If an operation is not supported, return an explicit typed error. Do not infer CLI availability from an adapter's presence in the crate; see [current status](status.md).

## Security and testing

Load credential values through configuration's environment-variable reference. Do not include credentials, request bodies or sensitive response content in debug output or error messages. Respect endpoint validation, transport and timeout controls at the integration boundary. See [Configuration](configuration.md) and [ADR 0005](adr/0005-secret-free-configuration.md).

Test mappings with synthetic fixtures and use `MockProvider` for runtime tests. Cover malformed responses, authentication failures, throttling, stream termination and credential redaction without real API keys. Run `cargo test -p ohmyhack-provider --locked`; see [Testing](testing.md) for other checks.
