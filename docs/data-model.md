# Data model

## Identifiers

The [core ID module](../crates/ohmyhack-core/src/id.rs) defines distinct types for sessions, messages, tool executions, approvals and audit events. A provider's tool-call ID correlates a proposed call with its result in the conversation; it is not the stored tool-execution ID.

## Conversation and tools

[`Message`](../crates/ohmyhack-core/src/message.rs) has a `MessageRole` (`system`, `user`, `assistant` or `tool`) and ordered `ContentBlock` values. Provider adapters translate between these shared types and their wire formats. Do not assume every block is plain text.

[`ToolDefinition`](../crates/ohmyhack-core/src/tool.rs) describes the tool name, description, input schema and runtime metadata. `ToolCall` is a proposal with arguments, not authority to execute. `ToolOutput` represents a tool result. See [Tool development](tool-development.md).

## Agent and persistence

`AgentRequest` carries a session ID, prompt and workspace. `AgentResult` contains the session ID, status, optional final message, iteration and tool-call counts, and token usage. `AgentLimits` bounds iterations, calls and elapsed execution time. See the [agent types](../crates/ohmyhack-core/src/agent.rs).

| Record | Purpose |
| --- | --- |
| `SessionRecord` | Workspace, provider/model, lifecycle status and timestamps |
| `MessageRecord` | Session ID, role, serialized content, sequence and timestamp |
| `ToolExecutionRecord` | Tool name, input and optional output, execution status and optional exit code or duration |
| `ApprovalRecord` | Session, tool, decision and optional reason |
| `AuditEvent` | Event kind, optional session ID, JSON payload and timestamp |

The [session models](../crates/ohmyhack-session/src/models.rs) and [audit types](../crates/ohmyhack-core/src/audit.rs) define the exact fields. Audit payloads and stored messages can contain sensitive data; do not assume they are safe to share.

## SQLite schema

The [initial migration](../crates/ohmyhack-session/migrations/0001_init.sql) defines `sessions`, `messages`, `tool_executions`, `approvals` and `audit_events`. The unique index on `(session_id, sequence)` keeps message positions distinct within a session. The runtime uses `SessionStore` rather than issuing SQL directly. SQLite is optional; see [ADR 0004](adr/0004-session-store-optional-sqlite.md).

## CLI JSON

CLI responses are command-specific. Do not use database rows or provider wire types as a substitute for the CLI output contract. See the [CLI reference](cli-reference.md) and the [output module](../crates/ohmyhack-cli/src/output.rs).
