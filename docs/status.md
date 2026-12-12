# Feature status

OhMyHack is alpha. Use `ohmyhack doctor` and `ohmyhack tools list` to inspect your build.

| Area | Available | Limitations |
| --- | --- | --- |
| Local review | Path search, attachment preview, findings review and export | Findings require human verification. |
| Text completion | Anthropic and OpenAI-compatible adapters, including compatible Gemini, Ollama, and vLLM endpoints | Non-streaming; model availability varies by provider. |
| Agent and terminal UI | Model/tool loop and local policy decisions | Use a trusted workspace. Approval does not isolate child processes. Use the CLI for exact attachment previews. |
| MCP | Stdio transport and tool router interface | The host must attach a router; a tool catalog entry does not mean a server is configured. |
| Engagement records | Scope, acceptance, approvals, revocation, and ledger verification | `engagement check` does not contact a target or execute an action. |
| Symbol search | Pattern matching | Not a compiler-backed index. |
| Storage | In-memory sessions or optional SQLite | Sessions and text history may contain sensitive data. |

Kernel sandboxing, SSE streaming, and parser-backed symbol indexing are not available. See [the roadmap](plan.md) and [security notes](security.md).
