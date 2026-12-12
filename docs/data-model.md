# Data model

Tipe domain, identifier, skema session, dan audit event. Sumber kebenaran ada di
`crates/ohmyhack-core` dan `crates/ohmyhack-session`.

## 1. Identifier

Semua ID adalah newtype string dengan prefix tetap, dibuat oleh macro `define_id!` di
`core/src/id.rs`. Tujuannya: tidak bisa tertukar secara tipe, mudah dibaca di log, dan stabil di
SQLite.

| Tipe | Prefix | Contoh | Dipakai oleh |
| --- | --- | --- | --- |
| `SessionId` | `ses` | `ses-2264cd5b-...` | session, audit, CLI |
| `MessageId` | `msg` | `msg-...` | `MessageRecord` |
| `ToolCallId` | `tc` | `tc-...` | `ToolCall`, `ContentBlock::ToolResult` |
| `ToolExecutionId` | `exec` | `exec-...` | `ToolExecutionRecord` |
| `ApprovalId` | `apr` | `apr-...` | `ApprovalRecord` |
| `AuditEventId` | `evt` | `evt-...` | `AuditEvent` |

Setiap ID mendukung `new()` (generate), `from(&str)` untuk fixture/test, `as_str()`, `Display`,
`Serialize`/`Deserialize` sebagai string, dan validasi prefix saat deserialisasi dari record store.

## 2. Conversation

```text
Message
├── role: MessageRole   { system, user, assistant, tool }
└── content: Vec<ContentBlock>
    ├── Text { text }
    ├── Json { value }
    ├── ToolUse { call: ToolCall }
    └── ToolResult { tool_call_id, content, is_error }
```

- `Message::system/user/assistant` membuat pesan teks.
- `Message::tool_result(...)` membuat role `tool` dengan satu block hasil tool.
- `Message::text()` menggabungkan semua block yang punya representasi teks.
- Tidak ada `Eq` pada `Message` karena `serde_json::Value`; gunakan `PartialEq`.

`ToolCall`:

```text
ToolCall { id: ToolCallId, name: String, arguments: Value }
```

`arguments` **tidak divalidasi** saat konstruksi; registry yang memvalidasi terhadap
`ToolDefinition::input_schema` sebelum eksekusi.

`ToolOutput`:

```text
ToolOutput { content: Vec<ContentBlock>, metadata: Value }
```

Metadata dipakai untuk informasi terstruktur (jumlah baris, `truncated`, path absolut yang sudah
dinormalisasi) dan tidak dikirim sebagai instruksi ke model.

## 3. Tool definition

```text
ToolDefinition {
    name, description, input_schema: Value,
    category: ToolCategory,
    permissions: Vec<PermissionKind>,
    timeout_ms: Option<u64>,
    max_output_bytes: Option<usize>,
}
```

`PermissionKind`: `read_filesystem`, `write_filesystem`, `delete_filesystem`, `execute_process`,
`network`, `git_write`, `mcp`.

Penting: permission adalah **deklarasi** yang dipakai policy/UI. Tool tidak pernah memberi dirinya
izin; `ToolRegistry` tidak membaca field ini untuk mengotorisasi apa pun.

## 4. Agent

```text
AgentRequest { session_id, prompt, workspace: PathBuf }
AgentLimits  { max_iterations, max_tool_calls, max_execution_seconds }
AgentResult  { status, final_text, usage, iterations, tool_calls, error }
AgentStatus  { idle, running, waiting_for_approval, completed, failed, cancelled }
TokenUsage   { input_tokens, output_tokens }  // total() saturating
```

`AgentStatus` adalah status **session** (persisten). Ini berbeda dari `Phase` internal state machine
(`Idle`, `Preparing`, `AwaitingModel`, `ExecutingTools`, `AwaitingApproval`, `Completed`, `Failed`,
`Cancelled`) yang tidak dipersistenkan.

## 5. Session records

`SessionRecord`:

| Field | Tipe | Catatan |
| --- | --- | --- |
| `id` | `SessionId` | primary key |
| `title` | `Option<String>` | belum diisi otomatis |
| `workspace_path` | `PathBuf` | canonical; session tidak boleh dipakai lintas workspace |
| `provider` | `String` | id provider saat session dibuat |
| `model` | `String` | model saat session dibuat |
| `created_at` | `i64` | epoch millis |
| `updated_at` | `i64` | epoch millis |
| `status` | `AgentStatus` | lifecycle |

`MessageRecord`: `id`, `session_id`, `role`, `content` (string), `sequence` (monoton per session),
`created_at`. Constraint unik `(session_id, sequence)`.

`ToolExecutionRecord`: `id`, `session_id`, `tool_name`, `input_json`, `output_json`,
`status` (`requested|running|succeeded|failed|cancelled|denied`), `error`, `started_at`,
`completed_at`.

`ApprovalRecord`: `id`, `session_id`, `tool_call_id`, `tool_name`, `decision`
(`allow|deny`), `reason`, `created_at`.

## 6. Audit

```text
AuditEvent {
    id: AuditEventId,
    session_id: SessionId,
    kind: AuditEventKind,
    payload: Value,
    created_at: i64,
}
```

`AuditEventKind`: `session_started`, `session_ended`, `context_built`, `context_compacted`,
`model_requested`, `model_responded`, `tool_requested`, `policy_evaluated`, `approval_requested`,
`approval_granted`, `approval_denied`, `tool_started`, `tool_completed`, `tool_failed`,
`process_executed`, `file_written`, `error`.

Aturan payload:

1. Tidak boleh berisi API key, token, cookie, atau isi file sensitif.
2. Path dicatat relatif terhadap workspace bila memungkinkan.
3. Alasan keputusan policy disertakan agar audit dapat direkonstruksi.
4. Payload adalah JSON object; jangan menyimpan string mentah tanpa struktur.

## 7. SQLite schema

File: `crates/ohmyhack-session/migrations/0001_init.sql`. Tabel: `sessions`, `messages`,
`tool_executions`, `approvals`, `audit_events`. Runtime menerapkan skema secara idempotent dari
`schema::SCHEMA`; file migrasi adalah referensi dan alat inspeksi manual.

Foreign key `ON DELETE CASCADE` dari semua tabel anak ke `sessions`. `PRAGMA foreign_keys = ON`
diaktifkan per koneksi.

Invariant yang diuji:

- message sequence unik dan monoton,
- audit event hanya untuk session yang ada,
- status terminal tidak kembali ke running,
- list session terurut `updated_at DESC`.

## 8. JSON output CLI

`--json` menggunakan JSON untuk keluaran terstruktur dan error CLI. `run` menulis satu object
JSON hasil run ke stdout (`session`, `status`, `iterations`, `tool_calls`, `usage`,
`final_message`). Contoh ringkasan persiapan:

```json
{
  "session": "ses-...",
  "workspace": "/path/to/project",
  "provider": "anthropic",
  "model": "claude-sonnet",
  "files_scanned": 42,
  "scan_truncated": false,
  "estimated_tokens": 1234,
  "context_messages": 3,
  "dropped_messages": 0,
  "phase": "awaiting_model",
  "sessions_persist": false
}
```

Field bisa bertambah antar versi minor; field yang ada tidak di-rename tanpa major version.
