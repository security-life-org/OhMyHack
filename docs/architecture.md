# Architecture

Dokumen ini menjelaskan alur runtime, tanggung jawab komponen, dan state machine agent. Untuk peta
crate lihat [structure.md](structure.md); untuk prinsip desain lihat [design.md](design.md).

## 1. Komponen runtime

| Komponen | Tanggung jawab | Tidak boleh |
| --- | --- | --- |
| CLI (`ohmyhack`) | composition root, parsing, output, exit code | mengeksekusi OS langsung |
| TUI | presentasi, input, approval UI (Phase 4) | memegang policy atau provider |
| `AgentRuntime` | orkestrasi run, state machine, audit | menaikkan izin tool |
| `ContextAssembler` | menyusun pesan dalam budget | membaca file tanpa batas |
| `LlmProvider` | transport ke model | mengeksekusi tool |
| `ToolRegistry` | validasi argumen, timeout, dispatch | memberi izin |
| `PolicyEngine` | keputusan deterministik | menjalankan efek samping |
| `Executor` | filesystem/process dengan batas | memutuskan izin |
| `SessionStore` | persistensi + audit | menyimpan secret |

## 2. Lifecycle satu run

### 2.1 Phase 0 — preparation (nyata)

```mermaid
sequenceDiagram
    participant CLI
    participant Runtime as AgentRuntime
    participant State as AgentState
    participant Store as SessionStore
    participant WS as Workspace
    participant Ctx as ContextAssembler

    CLI->>Runtime: prepare(AgentRequest)
    Runtime->>WS: WorkspaceRoot::open(workspace)
    WS-->>Runtime: canonical root
    Runtime->>State: apply(Start)
    Runtime->>Store: get_session(id)
    alt session exists
        Store-->>Runtime: SessionRecord + history
        Runtime->>Runtime: verify workspace match
    else new session
        Runtime->>Store: create_session(record)
    end
    Runtime->>Store: append_message(User, prompt)
    Runtime->>WS: scan(ScanOptions)
    WS-->>Runtime: WorkspaceSnapshot
    Runtime->>Ctx: build(ContextInput)
    Ctx-->>Runtime: ContextPackage
    Runtime->>Store: append_audit_event(SessionStarted/ContextBuilt)
    Runtime->>State: apply(ContextReady)
    Runtime-->>CLI: RunPreparation
```

Sifat penting:

- Workspace divalidasi **sebelum** session dibuat.
- Session milik workspace lain ditolak (`WorkspaceMismatch`) dan prompt tidak dipersistenkan.
- Prompt selalu menjadi pesan `User` terakhir di store.
- Audit ditulis sebelum state menjadi `AwaitingModel`.
- `prepare` tidak memanggil provider.

### 2.2 Phase 1 — execution loop (rencana)

```mermaid
sequenceDiagram
    participant Runtime as AgentRuntime
    participant State as AgentState
    participant Provider
    participant Policy
    participant Tools
    participant Gate as ApprovalGate
    participant Store as SessionStore

    Runtime->>State: apply(ModelResponded{tool_calls})
    alt no tool calls
        Runtime->>State: apply(Complete)
    else tool calls
        loop setiap ToolCall
            Runtime->>Policy: evaluate(PolicyAction)
            alt Deny
                Policy-->>Runtime: denial reason
                Runtime->>Store: audit + tool result(is_error)
            else RequireApproval
                Runtime->>State: apply(ApprovalRequested)
                Runtime->>Gate: request(ApprovalRequest)
                alt approved
                    Runtime->>State: apply(ApprovalGranted)
                    Runtime->>Tools: execute(call)
                else denied
                    Runtime->>State: apply(ApprovalDenied)
                end
            else Allow
                Runtime->>Tools: execute(call)
            end
        end
        Runtime->>State: apply(ToolResults)
        Runtime->>Provider: complete(context + tool results)
    end
```

## 3. State machine

Sumber: `crates/ohmyhack-agent/src/state.rs`.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Preparing: Start
    Preparing --> AwaitingModel: ContextReady
    AwaitingModel --> AwaitingModel: ModelResponded{0}
    AwaitingModel --> ExecutingTools: ModelResponded{n>0}
    ExecutingTools --> AwaitingApproval: ApprovalRequested
    AwaitingApproval --> ExecutingTools: ApprovalGranted
    AwaitingApproval --> AwaitingModel: ApprovalDenied
    ExecutingTools --> AwaitingModel: ToolResults
    AwaitingModel --> Completed: Complete
    Preparing --> Failed: Fail
    AwaitingModel --> Failed: Fail
    ExecutingTools --> Failed: Fail
    AwaitingApproval --> Failed: Fail
    Preparing --> Cancelled: Cancel
    AwaitingModel --> Cancelled: Cancel
    ExecutingTools --> Cancelled: Cancel
    AwaitingApproval --> Cancelled: Cancel
    Completed --> [*]
    Failed --> [*]
    Cancelled --> [*]
```

Aturan:

- `Cancel` diizinkan dari semua phase non-terminal dan langsung menjadi `Cancelled`.
- `Fail` menjadi `Failed` dari semua phase non-terminal.
- Phase terminal menolak event apa pun.
- `ModelResponded` menaikkan `iterations`; melebihi `max_iterations` menghasilkan
  `TransitionError::IterationLimit` **tanpa** mengubah counter.
- `ModelResponded { tool_calls: n }` menaikkan `tool_calls`; melebihi `max_tool_calls` menghasilkan
  `TransitionError::ToolCallLimit` tanpa mengubah counter atau phase.
- Transisi yang tidak terdaftar menghasilkan `TransitionError::Invalid`.

State machine murni: tidak ada I/O, tidak ada async, dapat diuji tanpa provider.

## 4. Context assembly

Input:

- system prompt (termasuk peringatan bahwa repository instructions adalah untrusted data),
- project instructions (`AGENTS.md`, `CLAUDE.md`, `.cursorrules`, dll.) dengan prioritas,
- repository summary dari `WorkspaceSnapshot::summary()`,
- riwayat percakapan,
- task pengguna.

Proses:

1. Setiap section punya `Priority` (critical/high/normal/low).
2. `ContextBudget` menghitung biaya dengan heuristik `bytes / 4`.
3. Section critical selalu dipertahankan; section lain dipotong dari prioritas terendah.
4. Compactor mempertahankan pesan terbaru dan melaporkan `dropped_messages`.
5. Output `ContextPackage` berisi `messages`, `estimated_tokens`, `sections`, `dropped_messages`.

Tidak ada file yang dimuat otomatis. Isi file masuk hanya melalui tool result, sehingga policy dan
output caps sudah berlaku sebelum data mencapai model.

## 5. Tool execution contract

```rust
#[async_trait]
pub trait Tool: Send + Sync + Debug {
    fn definition(&self) -> ToolDefinition;
    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError>;
}
```

Registry:

1. Cek tool terdaftar (implemented vs stub).
2. Validasi subset JSON Schema: `type`, `required`, `additionalProperties: false`.
3. Jalankan dengan `tokio::time::timeout`.
4. Hormati `CancellationToken`.
5. Kembalikan `ToolExecution { tool, output, duration_ms }`.

Registry **tidak** memanggil policy. Pemanggil (agent) wajib mengevaluasi policy sebelum
`execute`. Ini mencegah tool implementation menjadi jalur bypass.

`ToolContext` membawa `SessionId`, `FileSystem`, dan `CancellationToken`; tidak ada akses global ke
filesystem atau environment.

## 6. Process execution

`ProcessSpec` memuat:

- program absolut,
- argumen array,
- cwd (harus di dalam workspace),
- timeout,
- output cap.

`ProcessExecutor`:

1. Memvalidasi program absolut dan cwd.
2. Menyiapkan `Command` dengan environment kosong + allowlist.
3. Spawn; di Unix membuat process group baru.
4. Membaca stdout/stderr dengan cap.
5. Timeout → kill process group.
6. Cancellation → kill + `Cancelled`.

Tidak ada shell interpretation. Pipe dan redirection harus diekspresikan oleh program yang dipanggil,
bukan oleh harness.

## 7. Persistence

`SessionStore` (async trait):

- `create_session`, `get_session`, `list_sessions`, `update_status`,
- `append_message`, `messages`,
- `record_tool_execution`, `record_approval`,
- `append_audit_event`, `audit_events`.

In-memory dan SQLite memiliki invariant yang sama:

- session id unik,
- message sequence monoton,
- audit event hanya untuk session yang ada,
- status terminal tidak kembali ke running.

SQLite schema ada di `crates/ohmyhack-session/migrations/0001_init.sql`.

## 8. Concurrency dan cancellation

- Runtime async; provider dan tool call di-`await`.
- Setiap tool execution menerima `CancellationToken`; pre-cancelled context langsung gagal.
- Timeout proses menggunakan `tokio::time::timeout` + kill process group.
- TUI berjalan di thread blocking (`spawn_blocking`) ketika diluncurkan dari CLI async.
- Tidak ada shared mutable state tanpa sinkronisasi; registry/store diakses melalui `Arc`.

## 9. Error propagation

```
ToolError / ProviderError / PolicyError / SessionError / WorkspaceError
        │
        ▼
AgentError (transparent variants)
        │
        ▼
CliError (exit code mapping)
        │
        ▼
process exit code + human/JSON message
```

Exit code: `0` success, `1` failure, `2` usage, `3` config, `4` policy, `5` not implemented.

## 10. Extension points

| Titik | Trait | Phase |
| --- | --- | --- |
| Provider | `LlmProvider` | 1 |
| Tool | `Tool` | 1+ |
| Session backend | `SessionStore` | 0 |
| Approval | `ApprovalGate` | 1 |
| Symbol index | `SymbolIndex` | 2 |
| Retrieval | `ContextRetriever` | 2 |
| MCP transport | `McpClient` | 3 |
