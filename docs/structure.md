# Structure

Peta crate, modul, dan aturan dependensi. Jika dokumen ini dan `Cargo.toml` berbeda, `Cargo.toml`
adalah sumber kebenaran.

## 1. Workspace

Satu Cargo workspace, resolver 3, edition 2024, Rust stable ≥ 1.88. Semua crate berbagi
`[workspace.package]` dan `[workspace.lints]`; `unsafe_code = "forbid"` berlaku di seluruh workspace.

## 2. Dependency graph

```mermaid
graph TD
    core[ohmyhack-core]
    provider[ohmyhack-provider] --> core
    context[ohmyhack-context] --> core
    session[ohmyhack-session] --> core
    policy[ohmyhack-policy] --> core
    executor[ohmyhack-executor] --> core
    workspace[ohmyhack-workspace]
    mcp[ohmyhack-mcp] --> core
    tools[ohmyhack-tools] --> core
    tools --> executor
    tools --> workspace
    agent[ohmyhack-agent] --> core
    agent --> provider
    agent --> context
    agent --> session
    agent --> policy
    agent --> tools
    agent --> executor
    agent --> workspace
    agent --> engagement
    engagement[ohmyhack-engagement] --> core
    tui[ohmyhack-tui] --> core
    tui --> policy
    cli[ohmyhack-cli] --> agent
    cli --> core
    cli --> context
    cli --> engagement
    cli --> policy
    cli --> provider
    cli --> session
    cli --> tools
    cli --> workspace
    cli --> tui
```

Aturan:

1. `ohmyhack-core` tidak boleh bergantung pada crate internal lain.
2. `ohmyhack-provider`, `ohmyhack-context`, `ohmyhack-session`, `ohmyhack-policy`,
   `ohmyhack-executor`, `ohmyhack-workspace`, `ohmyhack-mcp`, dan `ohmyhack-engagement` hanya boleh
   bergantung pada `core` (plus crate eksternal).
3. `ohmyhack-tools` boleh bergantung pada `core`, `executor`, dan `workspace`; **tidak** pada policy.
   Otorisasi bukan tanggung jawab tool.
4. `ohmyhack-agent` adalah integrator; ia boleh bergantung pada seluruh lapisan domain.
5. `ohmyhack-tui` hanya bergantung pada `core` dan `policy` (event channel + approval gate);
   ia menerima abstraksi event, bukan memanggil provider langsung.
6. `ohmyhack-cli` adalah composition root; hanya CLI yang boleh merangkai semua komponen.

Tidak ada siklus. Jika sebuah fitur membutuhkan edge yang melanggar aturan ini, letakkan trait/tipe
di `core` atau buat crate baru.

## 3. Crate responsibilities

### `ohmyhack-core`

Tipe domain dan kontrak murni:

- `id` — `SessionId`, `MessageId`, `ToolCallId`, `ToolExecutionId`, `ApprovalId`, `AuditEventId`.
- `message` — `Message`, `MessageRole`, `ContentBlock`.
- `tool` — `ToolDefinition`, `ToolCall`, `ToolOutput`, `PermissionKind`, `ToolCategory`.
- `agent` — `AgentRequest`, `AgentLimits`, `AgentStatus`, `AgentResult`, `TokenUsage`.
- `audit` — `AuditEvent`, `AuditEventKind`.
- `config` — `Config` dan seluruh section, loader, validasi, template, writer.
- `util` — timestamp helper.

### `ohmyhack-provider`

- `traits::LlmProvider` — kontrak `complete`/`stream`/`list_models`.
- `types` — request/response/stream yang dinormalisasi.
- `registry` — koleksi adapter by id.
- `mock` — provider deterministik untuk test.
- `scaffold` — adapter yang gagal dengan `NotImplemented` (untuk kind yang belum ada adapter).
- `openai_compat` — adapter Chat Completions: teks + tool calls + `list_models`.
- `anthropic` — adapter Messages API: teks + tool_use + `list_models`.
- `gemini` — adapter Gemini via permukaan OpenAI-compatible.
- `wire` — validasi URL, body cap, retry-after, status mapping (dipakai semua adapter).
- `retry` — `RetryPolicy`: retryable-only, backoff + jitter, hormati `retry-after`.
- `breaker` — `CircuitBreaker`: fail-fast + cooldown; auth error tidak trip.
- `catalog` — metadata kapabilitas per `ProviderKind`.

### `ohmyhack-context`

- `budget` — `ContextBudget`, prioritas, estimasi token.
- `conversation` — render riwayat.
- `compactor` — pemotongan pesan terlama dengan batas.
- `assembler` — `ContextInput` → `ContextPackage`, termasuk project instructions yang ditandai untrusted.
- `repository` — ringkasan repository.
- `relevance` — skor leksikal path.
- `retriever` — trait `ContextRetriever` + `NoopRetriever`.

### `ohmyhack-policy`

- `action` — `PolicyAction`, `ActionCategory`, `ActionTarget`.
- `decision` — `PolicyDecision`.
- `engine` — evaluasi deterministik, containment, sensitive paths.
- `approval` — `ApprovalGate`, `DenyAllGate`, `AlwaysAllowGate`.
- `error` — `PolicyError`.

### `ohmyhack-executor`

Satu-satunya crate yang menyentuh OS atas nama tool:

- `boundary` — `WorkspaceBoundary`, resolusi path dan penolakan symlink.
- `filesystem` — `FileSystem` untuk read/write atomic/list dengan batas.
- `process` — `ProcessExecutor`, `ProcessSpec`, timeout, output caps, cancellation.
- `environment` — `EnvPolicy` allowlist.
- `output` — buffering output dengan cap.
- `timeout` — helper deadline.
- `sandbox` — `detect_sandbox`, `SandboxCapabilities`, `IsolationLevel` per OS.

### `ohmyhack-workspace`

- `discovery` — `WorkspaceRoot`.
- `scanner` — `ScanOptions`, `WorkspaceSnapshot`, `scan`.
- `languages` — deteksi bahasa dan `FileKind`.
- `manifests` — deteksi manifest (Cargo, npm, Python, Go, dsb.).
- `git` — metadata dari `.git` tanpa subprocess.
- `ignore` — daftar direktori yang dilewati.
- `index` — `WorkspaceIndex` (placeholder terstruktur).
- `symbols` — trait `SymbolIndex` + `NoopSymbolIndex`.

### `ohmyhack-session`

- `store` — trait `SessionStore`.
- `memory` — `InMemoryStore`.
- `models` — record session/message/tool execution/approval.
- `sqlite` — backend SQLite (feature `sqlite`).
- `schema` — migrasi dan query.
- `migrations/0001_init.sql`.

### `ohmyhack-tools`

- `traits::Tool` — kontrak eksekusi tool.
- `context::ToolContext` — session id, `FileSystem`, optional MCP router, cancellation token.
- `registry` — `ToolRegistry`, validasi schema, timeout, cancellation.
- `builtins` — 14 tool nyata: baca/tulis/hapus/edit file, list direktori, search (regex, simbol
  heuristik, referensi), run_shell, run_tests (harness terdeteksi), git_status/diff, inspect,
  mcp_call. Tidak ada stub tersisa.
- `error` — `ToolError`.

### `ohmyhack-mcp`

- `config` — `McpConfig`, `McpServerConfig`.
- `client` — trait `McpClient`, `McpTool`.
- `manager` — `McpManager`, namespacing `mcp__server__tool`.
- `stdio` — transport stdio JSON-RPC: handshake, deadline, kill on timeout, re-verifikasi advertisement.

### `ohmyhack-agent`

- `state` — state machine murni + limit.
- `runtime` — `AgentRuntime`: `prepare`, `run`/`run_prepared` (loop penuh: retry/breaker,
  policy + approval gate + engagement binding + audit), `AgentEngagement`.
- `error` — `AgentError` (timeout/cancel/tool tanpa `NotImplemented` generik).

### `ohmyhack-engagement`

- `model` — `Engagement`, `Acceptance`, `ActionKind`, statement hash dan validasi.
- `target` — `Target` (`domain`/`ip`/`cidr`) dan `RequestTarget` untuk origin konkret.
- `store` — `EngagementStore` dengan atomic write, mode ketat, dan penolakan symlink.
- `ledger` — `Ledger` hash-chained, approval single-use, lock file.
- `gate` — `ActionRequest`, `evaluate`, `validate_approval`, `classify_tool`; hanya keputusan policy.

### `ohmyhack-tui`

- `state` — `AppState`, key handling, transcript.
- `events` — `AgentEvent` channel + `ApprovalHub` + `ChannelApprovalGate`.
- `brand` — logo ASCII dan attribution `by sudo3rs`.
- `app` — render ratatui, empty state, approval modal, footer.
- `terminal` — lifecycle crossterm/ratatui, `run_with_agent` loop.
- `main` — binary `ohmyhack-tui`.

### `ohmyhack-cli`

- `cli` — grammar clap.
- `app` — config/workspace/store resolution.
- `commands/*` — satu modul per subcommand.
- `output` — human/JSON/quiet/verbose.
- `error` — exit codes.
- `main` — binary `ohmyhack`.

## 4. File layout

```
crates/<crate>/
├── Cargo.toml
└── src/
    ├── lib.rs          # dokumentasi crate + modul + re-export
    ├── <module>.rs
    └── <module>/       # submodule bila diperlukan
        ├── mod.rs
        └── ...
```

Konvensi:

- `lib.rs` mendokumentasikan status crate (implemented/scaffolded) dan re-export tipe publik.
- Modul privat dipakai untuk helper; tipe yang melewati batas crate harus `pub` dan
  `Serialize`/`Deserialize` bila dipersistenkan.
- Test unit berada di `mod tests` pada file yang sama; fixture filesystem memakai `tempfile`.
- Tidak ada `unsafe` (forbidden oleh lint workspace).

## 5. Lint dan format

- `rustfmt.toml` — konfigurasi format workspace.
- `clippy.toml` — ambang kompleksitas.
- `.github/workflows/ci.yml` — `fmt --check`, `clippy -D warnings`, `test --workspace`,
  `test --features sqlite`, `doc`.

## 6. Menambah crate baru

Checklist:

1. Tambahkan ke `members` dan `[workspace.dependencies]`.
2. Ikuti metadata package (`version.workspace`, `edition.workspace`, dll.).
3. Tambahkan `[lints] workspace = true`.
4. Dokumentasikan posisinya di graph dan alasan edge-nya.
5. Tambahkan test minimal dan pastikan `cargo clippy -D warnings` bersih.
