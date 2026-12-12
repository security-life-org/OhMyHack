# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) dan
[Semantic Versioning](https://semver.org/). Proyek belum mencapai 1.0; API dapat berubah.

## [Unreleased]

### Changed

- Renamed the project, CLI, TUI, and Rust crates to `ohmyhack`. Configuration and data defaults now use the new name. Existing files are not migrated automatically; see [configuration](docs/configuration.md#migrasi-dari-ohmycode).

### Added

- Assessment workflow catalog: `planner`, `pentest`, `red-team`, `exploit-development`,
  `code-review`, `findings-triage`, and `red-team-tabletop`, each with stages, evidence,
  exit criteria, and authorization requirements.
- `ohmyhack plan PROFILE [--objective TEXT] [--scope TEXT] [--prompt]` renders the offline plan
  and can include the exact model-facing prompt without sending it.
- `ohmyhack workflow list|show|run` previews (`--preview`) or sends (`--confirm`) a workflow
  prompt after `security.allow_provider_requests` and an interactive `yes`. The workflow never
  executes a tool or contacts a target; `exploit-development` is limited to authorized,
  isolated-lab PoC planning and review.
- TUI slash commands `/plan`, `/pentest`, `/redteam`, and `/exploit-dev` show the offline plan
  without arguments, or request approval for the model-backed workflow with an objective.

- Authorized-engagement foundation: `ohmyhack engagement init|list|show|accept|approve|revoke|check|log`
  stores exact scope (`domain`, `ip`, `cidr`) under `.ohmyhack/`, binds acceptance to a canonical
  statement hash, issues single-use approvals for `validate`/`intrusive`, and records every
  decision in a hash-chained append-only ledger. Commands evaluate policy only; they never run a
  tool or contact a target.
- ASCII branding: the TUI empty state and footer show the signed `ohmyhack` banner, and `init`
  prints the same attribution. The chat `/engagement` command offers read-only status.
- Full agent loop: `run` and `chat` execute provider ⇄ tool iterations with policy evaluation,
  approval gates (TTY/TTY-modal), retry/backoff + circuit breaker, and audited tool/approval
  records. Denials become error tool results; nothing executes without authorization.
- 14 implemented tools: `read_file`, `write_file`, `edit_file`, `delete_file`, `list_directory`,
  `search_files`, `search_symbols` (heuristic), `find_references` (heuristic), `run_shell`,
  `run_tests` (manifest-detected harness), `git_status`, `git_diff`, `inspect_project`,
  `mcp_call` (via attached MCP manager).
- Provider adapters with tool calls: Anthropic Messages tool_use, OpenAI-compatible Chat
  Completions (OpenAI/Ollama/vLLM/custom) with `tools`/`tool_choice`, Gemini via the compatible
  surface, plus `list_models()` for HTTP adapters and a shared bounded wire layer.
- Provider reliability: `RetryPolicy` (retryable-only, backoff + jitter, server `retry-after`)
  and `CircuitBreaker` (fail-fast with cooldown, auth errors never trip).
- MCP stdio JSON-RPC transport: `initialize` handshake, absolute-command allowlist, cleared env,
  per-operation deadline, kill on timeout/cancel, 8 MiB line cap, re-verified advertisement.
- TUI agent wiring: `AgentEvent` channel, tool-call cards, approval modal (allow once / deny),
  `ChannelApprovalGate` that parks the runtime until the operator answers.
- Structured run logging (`RunLogger`): bounded ring of session/tool/duration/error-kind fields;
  no prompts, file contents, or credentials.
- Agent-engagement binding: `with_engagement` checks non-observe tool calls against the accepted
  engagement scope (`classify_tool` + `evaluate`); out-of-scope actions are denied before approval.
- Executor hardening + honesty: symlink-denied resolve for every file op, TOCTOU regression tests,
  `SandboxStatus` notes that no kernel sandbox is applied (needs `unsafe`, forbidden here).

- 12-crate Rust workspace (edition 2024, resolver 3, `unsafe_code = "forbid"`).
- Domain types: typed IDs, messages/content blocks, tool contracts, agent limits, audit events.
- Configuration: TOML schema, loader, validation, template, secret-free writer with `0600`.
- Policy engine: deterministic matrix, workspace containment, sensitive-path denial, approval gates.
- Executor: symlink-aware boundary, bounded filesystem IO, restricted processes with environment
  allowlist, timeout, output caps, process-group termination on Unix.
- Workspace intelligence: `.gitignore`-aware scanning with caps, language detection, manifest
  detection, git metadata without subprocess.
- Context assembly: token budget with priority, compaction, project instructions marked untrusted.
- Session store: async trait, in-memory backend, optional SQLite backend with migrations.
- Tool registry: schema validation, timeout, cancellation, 14 implemented tools
  (`read_file`, `write_file`, `edit_file`, `delete_file`, `list_directory`, `search_files`,
  `search_symbols`, `find_references`, `run_shell`, `run_tests`, `git_status`, `git_diff`,
  `inspect_project`, `mcp_call`).
- Agent runtime: tested pure state machine, real `prepare()` (session, audit, scan, context),
  and audited model/tool loop with approval gates and engagement binding.
- Provider abstraction: `LlmProvider`, registry, deterministic mock, HTTP adapters with
  tool-call support and model discovery.
- MCP: config validation, client contract, manager with `mcp__server__tool` namespacing,
  stdio JSON-RPC transport with handshake, deadline, and audit.
- TUI shell: transcript, tool-call cards, approval modal, agent event channel, terminal restore.
- CLI: `init`, `chat`, `run`, `doctor`, `provider`, `model`, `config`, `session`, `tools`,
  `security`, with human/JSON output and stable exit codes.
- Documentation: design, security, structure, plan, architecture, configuration, CLI reference,
  data model, provider/tool development, MCP integration, testing, and seven ADRs.
- CI workflows for build/test/lint, security audit, and release artifacts.

### Known limitations

- Provider streaming (`stream`, SSE delta assembly) is not implemented.
- Symbol search is heuristic regex, not a Tree-sitter parser index.
- Live provider smoke test needs real credentials (gated by env var, not in CI).
- No kernel sandbox (Landlock/seccomp/containers need `unsafe`, forbidden by workspace lints).
- `run_tests` executes real project code; approve carefully and prefer filters.
