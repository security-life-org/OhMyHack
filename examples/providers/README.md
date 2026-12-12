# Provider examples

These configurations contain no API keys. `api_key_env` names an environment variable, not a credential. Provider requests are disabled by default, even for local endpoints.

```bash
ohmyhack --config examples/providers/ollama.toml doctor
ohmyhack --config examples/providers/openai-compatible.toml config validate
```

| File | Provider | Notes |
| --- | --- | --- |
| `ollama.toml` | Local Ollama | Loopback endpoint; no API key by default |
| `openai-compatible.toml` | OpenAI-compatible server, such as vLLM | Set `base_url` to your trusted endpoint |
| `anthropic.toml` | Anthropic | Reads `ANTHROPIC_API_KEY` from the environment |
| `read-only-audit.toml` | Anthropic | Illustrates restrictive audit settings |

For a compatible endpoint, point `base_url` at the API prefix (for example, `https://gateway.example/v1`); the adapter appends `/chat/completions`. Use HTTPS for remote endpoints. Set `default_model` to a model ID the endpoint serves.

`run --live --provider NAME` overrides `general.default_provider` for one request. Use `run --live --preview` to inspect the selected model and payload locally before sending. See [configuration](../../docs/configuration.md) for provider opt-in.
