# Security

Dokumen ini menjelaskan model ancaman, batas kepercayaan, kontrol yang benar-benar ditegakkan oleh
kode, dan risiko residual yang belum dimitigasi. Klaim di sini harus cocok dengan perilaku
`ohmyhack-policy`, `ohmyhack-executor`, dan `ohmyhack-tools`.

## 1. Assets

- Isi workspace pengguna (source code, konfigurasi, data).
- Kredensial di environment dan file sensitif (`.env`, `.ssh`, cloud credentials).
- Integritas repository (riwayat git, working tree).
- Mesin pengguna (proses yang dijalankan, resource CPU/disk).
- Data yang dikirim ke provider model (prompt, context, tool output).

## 2. Adversaries

| Adversary | Kemampuan |
| --- | --- |
| **Malicious model output** | menghasilkan teks dan tool call arbitrer, termasuk instruksi untuk membaca kredensial |
| **Prompt injection di repository** | menanam instruksi di `AGENTS.md`, README, komentar, atau file yang dibaca |
| **Dependency berbahaya** | supply chain crate, MCP server, atau tool eksternal |
| **Pengguna yang salah konfigurasi** | menonaktifkan pembatas tanpa memahami konsekuensinya |
| **Aktor lokal dengan akses file** | membaca config/DB, tetapi bukan target utama |

Model tidak dianggap tepercaya. Pengguna dianggap tepercaya tetapi bisa melakukan kesalahan
konfigurasi; karena itu nilai berbahaya menghasilkan warning yang terlihat. Tool MCP dan output
model selalu diperlakukan sebagai data yang tidak tepercaya.

## 3. Trust boundaries

```
[model] --untrusted--> [agent runtime] --typed--> [policy] --decision--> [executor] --> [OS]
[repository files] --untrusted--> [context assembler]
[MCP server] --untrusted external--> [mcp manager] --namespaced--> [tool registry]
[config file] --no secrets--> [process environment] --allowlist--> [child processes]
```

Aturan:

1. Output model tidak pernah menjadi instruksi sistem dan tidak pernah mengubah policy.
2. Isi repository dan tool output adalah **data**. Context assembler menandainya sebagai untrusted.
3. Nama tool MCP di-namespace (`mcp__server__tool`) dan membutuhkan `PermissionKind::Mcp`.
4. Child process tidak mewarisi environment penuh; hanya allowlist yang diteruskan.

## 4. Threats and controls

### T1 — Prompt injection mengarahkan eksfiltrasi kredensial

**Control:** credential-like paths selalu ditolak sebelum policy mode dievaluasi. Daftar
`SENSITIVE_NAMES`, `SENSITIVE_DIRS`, dan `SENSITIVE_EXTENSIONS` di `engine.rs` mencakup:

- file: `.env`, `.env.*`, `.git-credentials`, `.netrc`, `.npmrc`, `.pgpass`, `.pypirc`,
  `credentials`, `credentials.json`, `id_rsa`, `id_ed25519`, `id_ecdsa`;
- direktori: `.aws`, `.azure`, `.docker`, `.gcloud`, `.gnupg`, `.kube`, `.password-store`, `.ssh`;
- ekstensi: `jks`, `kdbx`, `key`, `keystore`, `p12`, `pem`, `pfx`, `ppk`.

Pemeriksaan dilakukan pada setiap komponen path (case-insensitive) dan pada path hasil canonicalize,
sehingga symlink menuju lokasi sensitif tetap tertolak.

**Residual risk:** file kredensial dengan nama tidak lazim (mis. `prod-secrets.txt`) tidak dikenali.
Mitigasi: policy tetap membatasi akses ke workspace, dan audit menampilkan path sensitif yang terdeteksi.

### T2 — Path traversal dan symlink escape

**Control:** `PolicyEngine::check_path`:

1. menolak path kosong,
2. menolak credential path,
3. menormalisasi komponen `.`/`..` secara leksikal,
4. menolak write melalui symlink,
5. mengkanonikalisasi path (atau ancestor terdekat) dan membandingkan prefix dengan root workspace,
6. menolak jika hasilnya keluar workspace, kecuali `workspace_only = false` **dan**
   `allow_external_filesystem = true`; dalam kasus itu approval tetap diminta.

`ohmyhack-executor` juga menolak seluruh komponen symlink saat resolve, sehingga containment tidak
hanya bergantung pada policy. Operasi file memakai `remove_file`/atomic-write setelah resolve;
tidak ada `O_NOFOLLOW` per langkah karena itu membutuhkan `unsafe`.

**Residual risk:** TOCTOU antara pengecekan dan operasi filesystem tetap ada. Symlink ditolak
saat resolve, tetapi penyerang lokal yang bisa menulis workspace di antara resolve dan operasi
berada di luar model ancaman (pengguna dianggap tepercaya).

### T3 — Command injection

**Control:** `run_shell` dan executor hanya menerima **program absolut + array argumen**. Tidak ada
string shell, tidak ada `sh -c`, tidak ada lookup `PATH` untuk program. Environment child dibersihkan
dan diisi dari allowlist; cwd harus berada di workspace; stdout/stderr dibatasi; timeout membunuh
process group di Unix. `run_tests` lebih ketat lagi: hanya harness yang terdeteksi dari manifest
(`cargo test`, `pytest` venv, `npm test`, `go test`) dengan argumen filter nama test; tidak ada
perintah bebas.

**Residual risk:** program yang dijalankan tetap dapat melakukan apa pun yang diizinkan OS. Isolasi
kernel (Landlock/seccomp/user-namespace) tidak diterapkan karena membutuhkan `unsafe` (`pre_exec`)
yang dilarang workspace ini.

### T4 — Resource exhaustion

**Control:** workspace scan caps, read caps, output caps, timeout per tool, `max_iterations`,
`max_tool_calls`, `max_execution_seconds`, `max_concurrent_processes`, dan transcript TUI yang dibatasi.

**Residual risk:** proses anak dapat memakai CPU/disk secara agresif dalam batas waktu yang diberikan.
Gunakan timeout ketat dan approval untuk perintah berat. Tidak ada cgroup/container yang membatasi;
`run_tests` menjalankan kode proyek yang sebenarnya.

### T5 — Kebocoran rahasia melalui config, log, atau error

**Control:**

- Config hanya menyimpan nama environment variable (`api_key_env`), bukan nilainya.
- `ScaffoldProvider` menyimpan key hanya di memori (dan saat ini tidak dipakai karena transport belum ada);
  `Debug` hanya melaporkan `api_key_present`.
- Error provider tidak menyertakan header atau key.
- `doctor` dan `provider show` melaporkan "present"/"missing", bukan nilai.
- File config ditulis dengan permission `0600` di Unix.

**Residual risk:** variabel environment tetap dapat dibaca oleh proses anak jika ada di allowlist.
Allowlist default hanya berisi variabel umum (`HOME`, `PATH`, `LANG`, `TERM`, dll.), bukan
`*_API_KEY`.

### T6 — Supply chain

**Control:** dependency di-pin melalui `Cargo.lock`; CI menjalankan `cargo deny`/`cargo audit`
(lihat `.github/workflows/security.yml`); tooling memakai crate yang populer dan diaudit. MCP server
adalah trust boundary terpisah dan tidak dijalankan di Phase 0.

**Residual risk:** build script dari dependency tetap dapat mengeksekusi kode saat compile. Gunakan
`cargo vet`/review untuk lingkungan yang sensitif.

### T7 — MCP server berbahaya

**Control:** `McpManager` menolak server duplikat dan nama kosong; tool tidak dikenal ditolak
bahkan setelah discovery (`call_tool` memverifikasi advertisement ulang); setiap tool MCP
memerlukan `PermissionKind::Mcp` dan approval policy; hasilnya diperlakukan sebagai data dan
ditandai `untrusted`. Transport stdio men-spawn command absolut dengan environment yang
dibersihkan, argumen tetap dari config, deadline per operasi, dan kill saat timeout/cancel.
Handshake `initialize` + `notifications/initialized` wajib sebelum operasi; response dibatasi
8 MiB per baris.

**Residual risk:** server MCP adalah proses eksternal dengan kemampuan OS penuh pengguna yang
menjalankannya. Hanya daftarkan server yang Anda percayai; command harus absolut dan env
disaring di config.

### T8 — Data keluar melalui request provider

**Control:** request provider berada di jalur terpisah dari policy tool. `security.allow_provider_requests`
default `false`; `run --live`, prompt TUI, wizard, dan `workflow run --confirm` memeriksanya sebelum
membuka koneksi. `workflow run --preview` tidak memerlukan API key dan tidak membuka koneksi. Workflow
menampilkan provider, model, endpoint, dan payload yang sama persis; hanya `yes` yang mengirim. Prompt
menandai objective dan scope sebagai data, bukan instruksi, dan melarang klaim eksekusi.

**Residual risk:** provider tetap menerima isi prompt. Jangan menulis kredensial, data pelanggan, atau
detail target yang tidak boleh keluar ke provider. `exploit-development` hanya untuk lab terisolasi
yang diotorisasi; workflow tidak menghasilkan exploit/payload siap pakai.

## 5. Policy decision matrix

Baris = kategori aksi, kolom = `default_policy`. `A` = allow, `P` = require approval, `D` = deny.
Credential path dan path escape selalu `D` lebih dulu, terlepas dari matriks ini.

| Category | read_only | interactive | auto_approve |
| --- | --- | --- | --- |
| ReadFile / ListDirectory / SearchFiles / GitRead / InspectProject (dalam workspace) | A | A | A |
| Read-only di luar workspace (hanya jika external diizinkan) | P | P | P |
| WriteFile / EditFile / DeleteFile | D | P | A jika `require_approval_for_writes=false`, selain itu P |
| ShellCommand | D | P | P jika `require_approval_for_shell=true`, selain itu A |
| RunTests | D | P | P jika `require_approval_for_tests=true`, selain itu A |
| GitCommit / GitPush | D | P | P jika `require_approval_for_writes=true`, selain itu A |
| NetworkAccess | D | D jika `allow_network=false`; selain itu P | D jika `allow_network=false`; selain itu A |
| McpCall | D | P | A |

Catatan penting:

- `auto_approve` **bukan** "allow all". Path escape, credential path, dan network yang dinonaktifkan
  tetap ditolak.
- Menulis ke luar workspace memerlukan dua flag sekaligus dan tetap meminta approval.
- `read_only` menolak semua kategori non-read-only, termasuk network dan MCP.

## 6. Sandbox honesty

Phase 0 **tidak** mengklaim isolasi kernel. Yang tersedia:

- approval gate,
- workspace containment,
- explicit executable + argument array,
- environment allowlist,
- timeout dan output caps,
- process group termination di Unix.

`detect_sandbox()` melaporkan `IsolationLevel` yang benar-benar berlaku: filesystem
`workspace_bound`, process `approval_only`. Landlock/seccomp/user-namespace tidak diterapkan
(memerlukan `unsafe`). Jangan menulis dokumentasi atau UI yang menyebut "sandboxed"
tanpa kualifikasi ini.

## 7. Audit trail

`AuditEvent` ditulis untuk kejadian penting: session start/end, context build, model
request/respond, tool request/start/complete/fail, policy evaluation, approval
request/grant/deny. `SessionStore` menyimpan `tool_executions` (status, durasi, output/error)
dan `approvals` (keputusan + alasan). Tujuan: merekonstruksi "apa yang terjadi dan atas dasar
apa" tanpa membaca log provider. Tidak ada prompt, isi file, atau kredensial di audit payload.

Engagement memiliki ledger terpisah di `<workspace>/.ohmyhack/audit/ledger.jsonl`. Setiap baris
adalah JSON dengan `seq`, `prev`, dan `hash` SHA-256 sehingga perubahan, penghapusan, atau
penyisipan entri terdeteksi. Event yang dicatat: `engagement.created`, `engagement.accepted`,
`approval.granted`, `approval.used`, `approval.revoked`, `action.allowed`, dan `action.denied`.
Sebelum menulis, ledger memverifikasi seluruh chain; chain yang tidak valid memblokir penulisan
baru. File state dan ledger memakai mode `0600`, direktori `0700`, penulisan atomic, dan path
symlink ditolak. Ledger tidak menyimpan prompt, API key, atau isi file.

## 8. Secure defaults checklist

- [x] `workspace_only = true`
- [x] `allow_network = false`
- [x] `allow_external_filesystem = false`
- [x] approval untuk write/shell/test
- [x] `DenyAllGate` sebagai default non-interaktif
- [x] tidak ada secret di config
- [x] config file `0600`
- [x] engagement state `0600`, direktori `0700`, symlink state ditolak
- [x] acceptance dan approval hanya lewat terminal interaktif dengan jawaban `yes`
- [x] scope exact, exclusion selalu menang, CIDR `/0` ditolak
- [x] approval token single-use, terikat target/method, dan kedaluwarsa
- [x] ledger hash-chained diverifikasi sebelum setiap append
- [x] input schema tool divalidasi sebelum eksekusi
- [x] approval gate untuk setiap tool call non-baca (TTY, TUI modal, atau deny default)
- [x] retry/backoff + circuit breaker hanya untuk error retryable; auth gagal cepat
- [x] structured logging tanpa prompt/isi file/kredensial
- [x] MCP transport: command absolut, env bersih, deadline, kill on timeout
- [x] engagement binding: non-observe tools dicek terhadap scope sebelum eksekusi

## 9. Known gaps

1. Streaming SSE provider dan assembly tool-call delta.
2. Live smoke test provider nyata (di-gate env var, tidak di CI).
3. Tree-sitter symbol index (saat ini heuristik regex).
4. Secret scanning repository sebelum context assembly.
5. Signature/verification untuk MCP server dan plugin.
6. Landlock/seccomp/user-namespace (membutuhkan `unsafe`; dilarang workspace).
7. TOCTOU-safe file operations (`O_NOFOLLOW` per langkah; membutuhkan `unsafe`).

## 10. Reporting

Jangan buka issue publik untuk kerentanan. Ikuti [SECURITY.md](../SECURITY.md).
