# Design

## Purpose and non-goals

OhMyHack is a terminal-based model harness built from independently testable components. Its design separates conversation handling, policy decisions, side effects and storage. It does not treat model output as authorization, claim that application-level limits constitute a sandbox, or report unimplemented behavior as success.

## Design principles

- **Keep policy outside the model.** A provider produces data. The host evaluates permissions and resolves required approvals.
- **Fail closed.** Missing configuration, denied actions and unavailable operations must not silently fall back to broader capabilities.
- **Keep decisions deterministic.** Evaluate typed actions with explicit inputs rather than asking a model to interpret policy.
- **Keep shared types small.** Place transport details in adapters and persistent representations in the session crate.
- **Bound work.** Control context size, runtime iterations, tool calls, execution time and captured output at the appropriate boundaries.

## Runtime and trust boundaries

The CLI supplies the selected workspace and configured services to the runtime. The provider receives an assembled request; it neither accesses the workspace directly nor executes a tool. Any data included in a remote model request crosses a separate disclosure boundary. Workspace text, model responses and external tool output remain untrusted data. Local configuration and user approvals govern authorization; they do not validate the contents returned by external systems.

See [Architecture](architecture.md) for lifecycle and module boundaries, [Security](security.md) for guarantees and limitations, and the [data model](data-model.md) for record definitions.

## Trade-offs and failure semantics

| Decision | Benefit | Trade-off |
| --- | --- | --- |
| [Rust workspace](adr/0001-rust-workspace.md) | Explicit crate boundaries with a shared build | Shared contract changes may affect multiple crates |
| [Separate policy engine](adr/0002-policy-engine-boundary.md) | Decisions are testable without a provider | Callers must supply accurate action metadata |
| [Fail-closed scaffolds](adr/0003-fail-closed-scaffolds.md) | Unsupported operations are distinguishable from success | A listed capability may still be unavailable |
| [Optional SQLite](adr/0004-session-store-optional-sqlite.md) | Lightweight default session store | In-memory history does not survive process exit |
| [Environment references for secrets](adr/0005-secret-free-configuration.md) | Configuration need not contain API key values | Users must provision credentials separately |
| [Heuristic token estimates](adr/0006-token-budget-heuristic.md) | No model-specific tokenizer is required | Providers can still reject an oversized request |
| [Namespace MCP tools](adr/0007-mcp-namespacing-trust.md) | Clear origin and fewer collisions | Additional naming and trust checks |

Prefer typed errors at component boundaries. Distinguish policy denials from provider, execution and persistence failures in diagnostics; never print credentials when reporting an error. See [current status](status.md) and the [plan](plan.md) for the difference between implemented behavior and planned work.
