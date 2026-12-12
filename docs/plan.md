# Plan

This document separates current implementation from future milestones. See the [harness roadmap](harness-roadmap.md) for operator-facing priorities.

## Current implementation

| Area | Status |
| --- | --- |
| Foundations | Rust 2024 workspace, typed domain objects, TOML configuration, deterministic policy, and approval gates |
| Workspace and context | `.gitignore`-aware discovery, language and manifest detection, context budgeting and compaction; repository instructions are untrusted |
| Sessions | In-memory store and optional SQLite persistence with migrations |
| Tools | 14 implemented built-ins; schema validation, deadlines, and cancellation |
| Agent runtime | Tested state machine, session and context preparation, model/tool loop, per-call policy and approval, and audit records |
| Providers | Text and tool calls via Anthropic Messages and OpenAI-compatible adapters, including Gemini; model discovery, retries, and circuit breaking |
| MCP | Namespaced tools and stdio JSON-RPC transport with handshake, allowlists, deadlines, and audit |
| CLI and TUI | Interactive transcript, tool-call cards, approval modal, terminal restoration, and local review commands |
| Engagement records | Exact scope matching, acceptance bound to a statement hash, single-use approvals, and a hash-chained audit ledger |
| Diagnostics | Bounded `RunLogger` stores structured run metadata, not prompts or credentials |
| Executor | Workspace containment, symlink checks, bounded I/O, restricted environment, and process-group termination; no kernel sandbox |
| Symbol lookup | Heuristic matching, not a parser-backed index |

## Milestones

### 0. Foundations — implemented

Configuration, workspace discovery, session storage, policy, bounded execution, and the tool registry provide the base for the runtime. Keep workspace builds, tests, lints, and the SQLite feature tests passing.

### 1. Provider transport and agent loop — core implemented

The runtime sends model requests, evaluates each tool call against policy, requests approval when required, and returns tool results to the provider. Mock-provider tests cover the full loop. Real-provider smoke tests require credentials and are not part of routine CI. Provider SSE streaming and tool-call delta assembly remain open.

### 2. Context and symbol indexing — planned

Build a parser-backed symbol index, rank retrieval by symbol and path relevance, and cache indexes with invalidation on file changes. Improve function summaries and per-file limits. Measure retrieval quality and context size on representative repositories.

### 3. Isolation and MCP — partial

MCP stdio transport and executor hardening are implemented. OS-level process and network isolation remain open. Keep sandbox detection honest and maintain regression tests for path containment, symlinks, timeout, and cancellation. `allow_network = false` is a tool policy, not a network sandbox.

### 4. Interactive experience — core implemented

The terminal interface receives agent events and supports allow-once or deny decisions. Improve navigation, diff review, and progress feedback without weakening approval boundaries. Complete live-provider verification in an interactive terminal.

### 5. Extensibility — planned

Design signed tool manifests, custom provider registration, and workspace-level policy with explicit precedence. Add plugin examples and tests that verify undeclared or unapproved actions cannot execute.

### 6. Release hardening — planned

Verify and sign release artifacts, publish an SBOM and provenance, test installation and supported CI targets, and benchmark workspace scanning and context assembly. Maintain dependency policy checks with `cargo deny` and review supply-chain changes.

## Engineering backlog

- Replace the `bytes / 4` token estimate with provider-aware counting.
- Add per-provider rate limiting.
- Expand regression coverage for denial paths, sensitive paths, and provider failures.
- Evaluate `cargo vet` for dependency review.
- Keep documentation in English and distinguish implemented features from plans.

## Definition of done

Relevant unit and integration tests pass. Update documentation and explain failure behavior. Reject unsafe defaults, avoid `unwrap()` on external input in production paths, and never log credentials or sensitive payloads.
