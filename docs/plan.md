# Plan

Roadmap dan status implementasi. Prinsipnya: setiap phase punya **exit criteria yang dapat diuji**,
dan fitur yang belum memenuhi criteria tetap berstatus *scaffolded*, bukan "hampir selesai".

## Status ringkas

| Layer | Status | Bukti |
| --- | --- | --- |
| Domain types (`core`) | Implemented | 14+ test, config validation |
| Config loader/template | Implemented | roundtrip, permission `0600`, update helper |
| Policy engine | Implemented | matriks mode, containment, sensitive paths |
| Executor containment | Implemented | boundary, filesystem, process, env, output, timeout |
| Workspace scan | Implemented | `.gitignore`, caps, git metadata tanpa subprocess |
| Context assembly | Implemented | budget, compaction, instructions untrusted |
| Session store | Implemented | in-memory + SQLite (feature) |
| Tool registry | Implemented | schema subset, timeout, cancellation |
| Built-in tools | 14 implemented / 0 scaffolded | `IMPLEMENTED_TOOLS` |
| Agent state machine | Implemented | transisi + limit teruji |
| Agent preparation | Implemented | session, prompt, scan, context, audit |
| Agent model/tool loop | Implemented | policy + approval gate + retry/breaker + audit |
| Provider abstraction | Implemented | trait, registry, mock |
| Provider HTTP adapters | Implemented (text + tool calls) | Anthropic, OpenAI-compat, Gemini + `list_models` |
| Provider reliability | Implemented | retry/backoff + circuit breaker |
| MCP manager | Implemented (aggregation) | namespacing, validasi |
| MCP transport | Implemented (stdio JSON-RPC) | handshake, allowlist, timeout, audit |
| TUI shell | Implemented | key handling, render, restore terminal |
| TUI agent wiring | Implemented | event channel + approval modal + run loop |
| Assessment workflows | Implemented | 7 profil, plan offline + prompt model dengan approval |
| Authorized engagements | Implemented | scope exact, acceptance hash, approval single-use, ledger hash-chained |
| Agent-engagement binding | Implemented | non-observe tools checked against scope |
| Structured logging | Implemented | `RunLogger` ring, no prompts/secrets |
| OS sandbox | Hardening only | containment + process-group; no kernel sandbox |
| Symbol index | Heuristic | regex-based, no parser |

Jumlah test workspace default: **307** (`cargo test --workspace`); dengan `--all-features`
menjadi **314**. Jalankan perintahnya untuk angka terkini. Dengan fitur `sqlite`,
`ohmyhack-session` menjalankan test tambahan untuk backend SQLite.

---

## Phase 0 — Foundations ✅

**Tujuan:** kerangka yang dapat dikompilasi, diuji, dan tidak berbohong tentang kemampuannya.

Deliverables:

- [x] 12 crate workspace awal, edition 2024, lint `unsafe_code = "forbid"` (kini 13 dengan
  `ohmyhack-engagement`).
- [x] Tipe domain + ID bertipe + serialisasi.
- [x] Config TOML tanpa secret, validasi, template, permission file.
- [x] Policy engine deterministik + approval gate.
- [x] Executor: containment, bounded IO, restricted process, sandbox reporting.
- [x] Workspace: discovery, scan, languages, manifests, git, index placeholder.
- [x] Context: budget, compaction, assembler, project instructions.
- [x] Session: trait, in-memory, SQLite opsional, migrasi.
- [x] Tools: registry, schema validation, 3 tool nyata, 11 stub eksplisit.
- [x] Agent: state machine + `prepare` nyata.
- [x] MCP: config, trait, manager, stdio stub.
- [x] TUI shell + CLI lengkap.
- [x] Dokumentasi: design, security, structure, plan, ADR, referensi.

**Exit criteria:**

1. `cargo build --workspace` sukses.
2. `cargo test --workspace` sukses.
3. `cargo clippy --workspace --all-targets -- -D warnings` sukses.
4. `cargo test -p ohmyhack-session --features sqlite` sukses.
5. CLI `init`, `doctor`, `run`, `security audit`, `tools list` berjalan dan jujur.
6. Tidak ada fitur yang mengklaim sukses tanpa melakukan pekerjaan.

**Status:** terpenuhi.

---

## Phase 1 — Provider transport + agent loop ✅

**Kemajuan:** `run` menjalankan loop penuh: Anthropic Messages (tool use), Chat
Completions untuk OpenAI/Ollama/vLLM/gateway custom, dan Gemini; `list_models`
tersedia di adapter HTTP. `run --live` tetap mendukung completion teks satu
putaran. Default-nya hanya prompt yang dikirim. `--file` menyertakan file
workspace yang lolos policy. Denial dan approval-reject menjadi error tool
result untuk model. Retry/backoff + circuit breaker membungkus provider call;
`RunLogger` mencatat event terstruktur tanpa prompt. Streaming SSE
(`LlmProvider::stream`) masih belum diimplementasikan.

**Tujuan:** satu run nyata dari prompt sampai jawaban final, dengan tool execution yang tunduk pada
policy.

Deliverables:

1. **HTTP client layer**
   - adapter Anthropic Messages API,
   - adapter OpenAI Chat Completions (dan OpenAI-compatible untuk Ollama/vLLM),
   - adapter Gemini,
   - normalisasi error: auth, rate limit, network, invalid response,
   - timeout, retry dengan backoff terbatas, cancellation.
2. **Agent loop**
   - `AwaitingModel` → `provider.complete`,
   - konversi `ResponseBlock::ToolUse` menjadi `ToolCall`,
   - evaluasi policy per tool call,
   - approval gate interaktif di CLI/TUI,
   - eksekusi tool via registry,
   - `ToolResult` masuk conversation,
   - iterasi sampai final/limit/cancel.
3. **Streaming**
   - `LlmProvider::stream` untuk teks,
   - tool-call assembly dari delta,
   - UI menampilkan progres.
4. **Audit**
   - `ToolExecutionRecord` + `ApprovalRecord` ditulis,
   - audit event untuk setiap tool call dan keputusan.
5. **CLI/TUI**
   - `run` benar-benar menjalankan loop,
   - TUI menampilkan tool call dan approval prompt.

**Exit criteria:**

- [x] Mock provider end-to-end test: prompt → tool call → hasil → jawaban final.
- [ ] Live smoke test dengan minimal satu provider (di-gate oleh env var; tidak dijalankan di CI default).
- [x] Denial path test: tool call yang ditolak policy menghasilkan tool result denial tanpa eksekusi.
- [x] Limit test: iterasi/tool call berhenti tepat pada batas.
- [x] Tidak ada secret di log.
- [ ] Streaming SSE (`LlmProvider::stream`) — belum diimplementasikan, keluar dari scope tahap ini.

**Risiko:** perbedaan format tool call antar provider; penanganan streaming yang kompleks. Mitigasi:
normalisasi di `types.rs`, test per adapter dengan fixture JSON.

---

## Phase 2 — Repository intelligence (sebagian; simbol heuristik)

**Catatan:** Tree-sitter belum diintegrasikan (keluar dari scope tahap ini).
`search_symbols` dan `find_references` memakai pola regex per bahasa dan
menandai hasilnya `heuristic` agar tidak dikira index parser.

**Tujuan:** konteks yang relevan tanpa mengirim seluruh repository.

Deliverables:

1. Tree-sitter symbol index (`SymbolIndex` nyata) untuk Rust, Python, JS/TS, Go.
2. Retrieval berbasis simbol + path relevance.
3. Incremental index dengan cache di `~/.cache/ohmyhack`.
4. Ringkasan file/fungsi yang lebih kaya.
5. Batas konteks per file dan deduplikasi.
6. Test kualitas retrieval pada fixture repository.

**Exit criteria:**

- Index 10k file di bawah target waktu yang ditetapkan (mis. < 10 detik di mesin referensi).
- Symbol lookup akurat pada fixture multi-bahasa.
- Context package tidak melebihi budget dan melaporkan truncation.

---

## Phase 3 — Sandboxing + MCP (MCP selesai; sandbox tetap hardening)

**Tujuan:** isolasi nyata dan integrasi eksternal yang aman.

**Catatan:** Landlock/seccomp/user-namespace tidak diterapkan karena butuh
`unsafe` (`pre_exec`) yang dilarang workspace (`unsafe_code = "forbid"`).
Yang diterapkan: containment path, environment allowlist, process group, dan
kill on timeout/cancel. `detect_sandbox()` melaporkan capability tanpa
mengklaim isolasi yang tidak ada.

Deliverables:

1. **Sandbox**
   - Landlock (Linux) untuk filesystem/network,
   - seccomp untuk syscall berbahaya,
   - pelaporan capability yang jujur,
   - fallback yang jelas saat tidak tersedia.
2. **MCP**
   - JSON-RPC stdio transport,
   - lifecycle server (spawn, initialize, shutdown),
   - allowlist command/env,
   - timeout dan cancellation,
   - namespaced tool definitions masuk registry,
   - audit untuk setiap call.
3. **TOCTOU hardening**
   - operasi file dengan `O_NOFOLLOW`/dirfd,
   - test symlink race.

**Exit criteria:**

- [x] Escaping workspace gagal meskipun policy dilewati (boundary + symlink test).
- N/A — network diblokir oleh policy (`allow_network = false`), bukan sandbox kernel.
- [x] MCP server contoh berjalan, tool-nya terdaftar, dan call-nya diaudit (fixture stdio + kill deadline).
- [x] Sandbox report cocok dengan perilaku nyata di Linux (tidak mengklaim Landlock/seccomp).

---

## Phase 4 — Interactive experience ✅ (inti selesai)

**Tujuan:** TUI yang benar-benar menjalankan agent dan approval.

**Catatan:** `chat` kini menjalankan agent loop penuh lewat `run_with_agent`:
event channel, tool-call cards, dan approval modal (allow once / deny). Yang
belum: streaming token, session resume di TUI, dan diff view.

Deliverables:

1. Event channel antara agent dan TUI.
2. Streaming transcript, tool call cards, diff view.
3. Approval modal (allow once / allow for session / deny).
4. Session resume dan history.
5. Keyboard shortcuts dan accessibility dasar.
6. Error recovery tanpa meninggalkan terminal rusak.

**Exit criteria:**

- [x] End-to-end interaktif dengan mock (event channel + approval hub teruji).
- [x] Approval denial terlihat jelas dan tidak mengeksekusi tool.
- [x] Terminal kembali normal setelah panic/exit (restore guard).
- [ ] Live provider nyata di TUI belum diverifikasi dengan kredensial; streaming token belum ada.

---

## Phase 5 — Extensibility

**Tujuan:** tool/provider eksternal tanpa mengorbankan policy.

Deliverables:

1. Plugin tool manifest + signature verification.
2. Custom provider registration.
3. Project-level configuration (`.ohmyhack/config.toml`) dengan precedence yang jelas.
4. Policy profile per workspace.
5. Dokumentasi dan contoh plugin.

**Exit criteria:**

- Plugin tidak dapat mengeksekusi tanpa permission yang dideklarasikan dan disetujui.
- Precedence config terdokumentasi dan diuji.

---

## Phase 6 — Release hardening

**Tujuan:** distribusi yang dapat dipercaya.

Deliverables:

1. Reproducible builds dan artefak release.
2. SBOM + signing (SLSA/Sigstore).
3. Fuzzing untuk parser config/schema.
4. Benchmark performa scan/context.
5. Dokumentasi instalasi Fedora, Homebrew, cargo install.
6. Kebijakan deprecation dan versioning.

**Exit criteria:**

- Release artifacts terverifikasi.
- Fuzz target berjalan di CI terjadwal tanpa crash.
- `cargo deny` bersih.

---

## Prioritas security assessment

Workflow assessment (`planner`, `pentest`, `red-team`, `exploit-development`, `code-review`,
`findings-triage`, `red-team-tabletop`) menghasilkan rencana offline yang dapat ditinjau, lalu
prompt model yang hanya dikirim setelah `security.allow_provider_requests` aktif dan operator
mengetik `yes` pada preview yang sama. Workflow tidak menjalankan tool atau menguji target.
`exploit-development` dibatasi pada lab terisolasi yang diotorisasi dan tidak menghasilkan
exploit/payload siap pakai. Prioritaskan secure code review read-only, triage temuan, Rules of
Engagement, emulasi adversary yang deconflicted, evaluasi coverage deteksi, dan pelaporan
remediasi. Pemilihan provider tidak memberikan akses tool atau izin tambahan.

## Engineering backlog (lintas phase)

- [ ] Tokenizer nyata untuk provider yang mendukung (ganti heuristik `bytes/4`).
- [ ] Rate limiter per provider.
- [ ] Retry budget dan circuit breaker.
- [ ] Structured logging dengan korelasi session/tool call.
- [ ] Metrics (opsional, lokal).
- [ ] `cargo vet`/supply-chain review.
- [ ] Integration test harness untuk CLI dengan assert_cmd.
- [ ] Property-based test untuk path normalization.
- [ ] Dokumentasi bahasa Indonesia/Inggris konsisten.

## Definition of done (semua phase)

1. Kode terformat dan clippy bersih.
2. Test unit + integration relevan lulus.
3. Dokumentasi diperbarui (design/security/plan).
4. Tidak ada `unwrap()` di jalur produksi untuk input eksternal.
5. Tidak ada secret atau data sensitif di log/test fixture.
6. Perilaku gagal eksplisit dan dapat diaudit.
