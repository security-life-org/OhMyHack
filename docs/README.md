# Documentation

Mulai dari [instalasi](install.md), lanjutkan ke [contoh penggunaan](usage.md), lalu cek [status fitur dan batas integrasi](status.md). Untuk pelaporan privat lihat [Security policy](../SECURITY.md); untuk partisipasi publik lihat [Contributing](../CONTRIBUTING.md) dan [Code of Conduct](../CODE_OF_CONDUCT.md).

## Reading order

If you are new to the project, read in this order:

1. [design.md](design.md) — what the system is and why it is shaped this way.
2. [security.md](security.md) — the threat model and the guarantees the code enforces.
3. [structure.md](structure.md) — crate and module map.
4. [architecture.md](architecture.md) — request lifecycle and state machine.
5. [plan.md](plan.md) — what is implemented now and what comes next.

## Reference

- [cli-reference.md](cli-reference.md) — every command, flag, exit code, JSON shape.
- [configuration.md](configuration.md) — configuration schema and environment variables.
- [data-model.md](data-model.md) — core types, identifiers, session schema, audit events.
- [provider-development.md](provider-development.md) — implementing a provider adapter.
- [tool-development.md](tool-development.md) — implementing a tool safely.
- [mcp-integration.md](mcp-integration.md) — Model Context Protocol design and status.
- [testing.md](testing.md) — test strategy and local verification.

## Decisions

Architecture decision records live in [adr/](adr/):

| ADR | Decision |
| --- | --- |
| [0001](adr/0001-rust-workspace.md) | Single Rust workspace with a strict dependency direction |
| [0002](adr/0002-policy-engine-boundary.md) | Policy is a separate deterministic engine, not tool logic |
| [0003](adr/0003-fail-closed-scaffolds.md) | Unimplemented features fail closed with explicit errors |
| [0004](adr/0004-session-store-optional-sqlite.md) | In-memory store by default, SQLite behind a feature |
| [0005](adr/0005-secret-free-configuration.md) | Configuration references secrets by environment variable |
| [0006](adr/0006-token-budget-heuristic.md) | Documented `bytes / 4` estimate with exact accounting |
| [0007](adr/0007-mcp-namespacing-trust.md) | MCP tools are namespaced external trust boundaries |

## Status vocabulary

Documentation uses three words precisely:

- **Implemented** — compiled, tested, and usable today.
- **Scaffolded** — types/contracts exist and are tested, but the capability returns an explicit
  `NotImplemented` error. Nothing is simulated.
- **Planned** — designed but not present in the codebase yet.
