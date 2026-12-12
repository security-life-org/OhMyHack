# Architecture

The CLI composes provider, context, policy, tools, workspace and session services. `AgentRuntime` coordinates them; adapters do not own the conversation or authorize actions. See [workspace structure](structure.md) and [design principles](design.md).

## Run lifecycle

1. `AgentRuntime::prepare` validates the workspace, creates or loads the session, and assembles context from the request and available history. A resumed session must use its original workspace.
2. `run_prepared` uses the prepared request to start the bounded runtime loop. Provider responses contain text and may include proposed tool calls. Infrastructure failures and unsupported operations remain explicit errors.
3. Proposed calls go through runtime policy and any applicable approval checks before dispatch. A denial is returned as a tool result, not executed. The runtime records outcomes through the session store.

The runtime loop is implemented; that does not imply that every CLI/provider configuration can run it. See [current status](status.md).

## State machine and context

`AgentState::apply` enforces valid transitions and counts model iterations and tool calls. Preparation, waiting for a model, waiting for approval and executing tools are distinct phases; completed, failed and cancelled are terminal. The runtime also applies elapsed-time and cancellation controls.

The context crate assembles and trims input within an estimated token budget. The estimate is separate from usage reported by a provider. Workspace text, prior messages and tool outputs remain untrusted content, even after inclusion in a request.

## Execution and persistence

The tool registry provides definitions and dispatch; it is not an authorization boundary. Where subprocesses are needed, the executor owns process configuration, environment filtering, timeouts and bounded output. These controls are not a guarantee of OS-level isolation; see [Security](security.md).

`SessionStore` abstracts session records, ordered messages, tool results, approvals and audit events. The default in-memory session store does not survive process exit. SQLite is feature-gated. See the [data model](data-model.md) for record and schema details.

## Extension points

- [Provider development](provider-development.md): implement an adapter without taking ownership of policy or tools.
- [Tool development](tool-development.md): define and test a narrow capability without bypassing runtime policy.
- [MCP integration](mcp-integration.md): treat external servers as a separate trust boundary.
- [Plan](plan.md): planned work and milestones.
