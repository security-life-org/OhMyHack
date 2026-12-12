# Structure

## Workspace and dependency direction

The [root manifest](../Cargo.toml) defines a single Rust workspace with 13 crates, Rust edition 2024 and resolver 3. `ohmyhack-core` has no internal dependencies. Higher layers compose lower layers: tools use workspace and executor services, the agent coordinates domain crates, and the CLI wires the application together. Lower layers must not depend on the agent or CLI. Consult each crate manifest for exact dependency edges.

## Crate responsibilities

| Crate | Responsibility |
| --- | --- |
| `ohmyhack-core` | Shared IDs, configuration, messages, tool definitions, agent and audit types |
| `ohmyhack-provider` | Provider trait, adapters, catalog, retries and circuit breaker |
| `ohmyhack-context` | Context assembly, conversation history, retrieval and budget accounting |
| `ohmyhack-policy` | Typed action evaluation and approval abstractions |
| `ohmyhack-executor` | Process, filesystem, environment and output controls |
| `ohmyhack-workspace` | Workspace paths and repository operations |
| `ohmyhack-session` | Session records and stores, including feature-gated SQLite |
| `ohmyhack-tools` | Tool contract, built-ins and registry |
| `ohmyhack-mcp` | MCP client, transport and server management abstractions |
| `ohmyhack-agent` | Runtime orchestration and run state machine |
| `ohmyhack-engagement` | Scope definitions and validation |
| `ohmyhack-tui` | Terminal presentation and interaction |
| `ohmyhack-cli` | Argument parsing, command dispatch and application wiring |

## File layout and conventions

- `crates/<crate>/src/`: implementation and module-level unit tests.
- `crates/ohmyhack-cli/src/commands/`: command implementations; shared rendering and argument handling live alongside this directory.
- [`crates/ohmyhack-session/migrations/`](../crates/ohmyhack-session/migrations/): SQLite migrations.
- [`tests/`](../tests/): repository-level smoke checks and fixture guidance.
- [`examples/`](../examples/): example configuration and supporting files.
- [`docs/`](README.md): documentation and architecture decision records.

Use `rustfmt`, keep shared contracts in the smallest appropriate crate, and document cross-crate interfaces. See [Testing](testing.md) for the workspace checks and [Architecture](architecture.md) for how the crates interact at runtime.
