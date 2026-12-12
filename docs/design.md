# Design

`ohmyhack` adalah agentic coding harness yang dirancang dengan asumsi bahwa **model bisa salah,
compromised, atau disuruh oleh prompt injection**. Karena itu, keamanan tidak boleh bergantung pada
kepatuhan model. Dokumen ini menjelaskan tujuan desain, prinsip, model runtime, dan tradeoff yang
diambil.

## 1. Purpose

Membangun harness lokal yang:

- dapat membaca dan memahami repository tanpa mengirim seluruh isi repository ke model,
- dapat menjalankan tool yang mengubah filesystem atau menjalankan proses, tetapi hanya setelah
  keputusan policy yang deterministik,
- dapat diaudit: setiap sesi, pesan, tool execution, approval, dan keputusan punya jejak,
- jujur tentang apa yang belum diimplementasikan.

### Non-goals (Phase 0–1)

- Bukan IDE dan bukan language server.
- Bukan layanan multi-tenant; satu proses melayani satu pengguna lokal.
- Bukan jaminan isolasi kernel. Sandboxing adalah Phase 3 dan akan dilabeli sesuai kemampuannya.
- Bukan framework agent generik; tool dan runtime sengaja dibatasi.

## 2. Design principles

### 2.1 Policy outside the model

Model hanya menghasilkan *usulan* (`ToolCall`). Jalur keputusan selalu:

```
model output -> typed ToolCall -> policy decision -> executor -> audit
```

Tidak ada API di mana adapter provider atau implementasi tool dapat menaikkan izinnya sendiri.
`PermissionKind` pada `ToolDefinition` adalah deklarasi, bukan pemberian izin.

### 2.2 Deny by default, allow by explicit configuration

Nilai default `SecurityConfig` menolak network, membatasi filesystem ke workspace, dan meminta
approval untuk write/shell/test. Untuk membuka akses, pengguna harus mengubah konfigurasi secara
eksplisit; tidak ada flag "yolo" implisit.

### 2.3 Fail closed, never fake success

Fitur yang belum ada mengembalikan error eksplisit:

- `ProviderError::NotImplemented`
- `ToolError::NotImplemented`
- `McpError::NotImplemented`
- `AgentError::NotImplemented`

Ini mencegah pengguna mengira sebuah operasi berhasil padahal tidak terjadi apa-apa. Prinsip ini
juga berlaku pada TUI: shell menampilkan pesan bahwa agent loop belum terhubung.

### 2.4 Determinism over cleverness

Policy engine adalah fungsi murni dari (`SecurityConfig`, `PolicyAction`, filesystem metadata).
Tidak ada panggilan model, tidak ada heuristik probabilistik, tidak ada async. Urutan evaluasi
tertulis dan diuji. Hasil yang sama untuk input yang sama.

### 2.5 Core stays small

`ohmyhack-core` hanya berisi tipe domain dan helper murni. Crate ini tidak boleh bergantung pada
provider, tools, policy, executor, atau UI, sehingga semua subsistem dapat menggunakannya tanpa
siklus dependensi.

### 2.6 Bounded everything

Setiap operasi yang menyentuh dunia luar punya batas:

| Operasi | Batas |
| --- | --- |
| Workspace scan | `max_files`, `max_depth`, skip dirs, `.gitignore` |
| File read | `max_output_bytes` per read |
| Process output | cap terpisah untuk stdout/stderr |
| Process runtime | timeout per tool + `max_execution_seconds` per run |
| Context | token budget per section dengan prioritas |
| Session transcript | TUI membatasi 500 pesan; store memakai limit query |

## 3. System context

```mermaid
flowchart LR
    User[User] --> CLI[ohmyhack CLI / TUI]
    CLI --> Agent[Agent runtime]
    Agent --> Context[Context assembler]
    Agent --> Provider[LlmProvider]
    Agent --> Tools[Tool registry]
    Tools --> Policy[Policy engine]
    Policy -->|allow / approval / deny| Exec[Executor]
    Exec --> FS[(Workspace)]
    Exec --> Proc[(Processes)]
    Agent --> Store[(Session store)]
    Provider -. Phase 1 .-> Net[(Provider API)]
```

Garis putus-putus adalah batas yang belum aktif di Phase 0.

## 4. Domain model

Ringkasan; detail di [data-model.md](data-model.md).

- `SessionId`, `MessageId`, `ToolCallId`, `ToolExecutionId`, `ApprovalId`, `AuditEventId` —
  newtype string dengan prefix, sehingga tidak bisa tertukar.
- `Message` / `ContentBlock` — percakapan provider-agnostik.
- `ToolDefinition` / `ToolCall` / `ToolOutput` — kontrak tool.
- `AgentRequest` / `AgentLimits` / `AgentResult` — kontrak run.
- `AuditEvent` — payload JSON + kind + timestamp + session.

Semua tipe yang melewati batas crate adalah `Serialize`/`Deserialize`, sehingga dapat dipersistenkan
dan diuji tanpa provider nyata.

## 5. Runtime model

### 5.1 Preparation (implemented)

`AgentRuntime::prepare` melakukan pekerjaan nyata:

1. `WorkspaceRoot::open` memvalidasi dan mengkanonikalisasi workspace.
2. State machine menerima `Start`.
3. Session dibuat atau dimuat; workspace harus cocok dengan session lama.
4. Prompt pengguna dipersistenkan sebagai pesan `User`.
5. Workspace dipindai dengan batas keras.
6. Project instructions (`AGENTS.md`, dll.) ditemukan dan ditandai **untrusted**.
7. Context package dirakit dengan budget prioritas.
8. Audit event `SessionStarted` dan `ContextBuilt` ditulis.
9. State machine menerima `ContextReady`.

Kegagalan pada langkah mana pun mengembalikan error; tidak ada state setengah jadi yang dilaporkan
sebagai sukses.

### 5.2 Execution loop (Phase 1)

Rencana:

```
AwaitingModel -> provider.complete(context)
              -> jika tool calls: ExecutingTools -> policy -> executor -> ToolResults
              -> AwaitingModel (iterasi berikutnya)
              -> jika final: Complete
```

State machine sudah ada, teruji, dan menegakkan `max_iterations`, `max_tool_calls`, serta transisi
yang legal. Yang belum ada adalah koneksi ke provider dan eksekusi tool di dalam loop.

### 5.3 Session persistence

`SessionStore` adalah trait async. Implementasi:

- `InMemoryStore` — default build, dipakai test, deterministik.
- `SqliteSessionStore` — di belakang feature `sqlite`, dengan migrasi SQL dan skema yang sama.

CLI menyatakan secara eksplisit ketika build berjalan tanpa `sqlite`: session hanya hidup selama
proses.

## 6. Trust boundaries

| Boundary | Data | Perlakuan |
| --- | --- | --- |
| Model → harness | teks, tool call | tidak dipercaya; argumen divalidasi schema + policy |
| Repository → context | file, `AGENTS.md`, README | ditandai *untrusted data* di system prompt |
| Tool output → context | stdout, isi file | tetap data, tidak pernah instruksi |
| MCP server → harness | tool list, hasil | eksternal; butuh permission `Mcp`, nama di-namespace |
| Harness → OS | path, proses | executor menegakkan containment + allowlist |
| Config → process | API key env name | nilai rahasia tidak pernah ditulis |

Prompt injection tidak "diselesaikan" oleh prompt engineering. Pertahanannya adalah policy yang tidak
dapat diubah oleh output model.

## 7. Key tradeoffs

### 7.1 Deterministic policy vs fleksibilitas

Policy matrix kaku: beberapa operasi legal selalu butuh approval. Tradeoff-nya adalah UX yang lebih
"rewel", tetapi keputusan dapat diuji dan diaudit. `auto_approve` tersedia untuk otomasi, tetapi tetap
tunduk pada larangan boundary dan credential path.

### 7.2 Heuristic token counting

Phase 0 memakai `bytes / 4` alih-alih tokenizer penuh. Alasannya: tidak ada dependensi model-specific,
cepat, dan cukup konservatif. `ContextBudget::try_consume` memungkinkan akuntansi tepat ketika
tokenizer tersedia. Tradeoff: estimasi bisa meleset untuk bahasa non-Latin; karena itu budget diberi
margin dan pemotongan dilaporkan (`truncated`).

### 7.3 Stub tools terdaftar

11 tool stub didaftarkan dengan schema dan permission yang benar. Alternatifnya adalah tidak
mendaftarkannya sama sekali, tetapi itu membuat model tidak tahu kemampuan yang direncanakan dan
menyembunyikan status implementasi. Stub yang mengembalikan error eksplisit lebih jujur.

### 7.4 Executor menolak seluruh symlink

Containment yang ketat: komponen symlink di dalam workspace tidak diikuti untuk operasi write.
Tradeoff: beberapa layout repo (mis. symlink ke generated sources) tidak bisa ditulis otomatis.
Keamanan dipilih di atas kenyamanan; perilaku ini didokumentasikan dan diuji.

## 8. Failure semantics

| Kegagalan | Perilaku |
| --- | --- |
| Config tidak valid | perintah menolak berjalan; `config validate` melaporkan field |
| Workspace hilang | error sebelum session dibuat |
| Session milik workspace lain | `WorkspaceMismatch`, prompt tidak dipersistenkan |
| Path keluar workspace | `Deny`, tool tidak dijalankan |
| Credential path | `Deny` tanpa memandang mode |
| Approval tidak tersedia | `DenyAllGate` menolak; tidak ada default allow |
| Timeout proses | proses dibunuh (process group di Unix), error `Timeout` |
| Output melebihi cap | dipotong dan ditandai `truncated` |
| Provider belum ada | `NotImplemented`, exit code 5 di CLI |
| MCP server gagal | discovery gagal total, bukan daftar tool parsial |

## 9. Extensibility points

- **Provider**: implementasikan `LlmProvider`, daftarkan di `ProviderRegistry`.
- **Tool**: implementasikan `Tool`, daftarkan di `ToolRegistry`; policy tetap di luar.
- **Session backend**: implementasikan `SessionStore`.
- **Symbol index**: implementasikan `SymbolIndex` (Phase 2).
- **Retriever**: implementasikan `ContextRetriever` (Phase 2).
- **MCP transport**: implementasikan `McpClient` (Phase 3).
- **Approval gate**: implementasikan `ApprovalGate` untuk UI/otomasi.

## 10. Status

Lihat [plan.md](plan.md) untuk matriks Implemented/Scaffolded/Planned per modul dan exit criteria tiap
phase.
