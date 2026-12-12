# Testing

Strategi test, perintah lokal, dan apa yang sengaja tidak diuji di Phase 0.

## 1. Prinsip

1. **Test perilaku, bukan implementasi.** Fokus pada invariant keamanan: containment, denial,
   limit, dan status yang jujur.
2. **Deterministik.** Tidak ada network, tidak ada waktu nyata yang diandalkan, tidak ada test yang
   bergantung pada isi home directory.
3. **Fixture di tempdir.** Setiap test filesystem membuat `tempfile::tempdir()` sendiri.
4. **Tidak ada secret.** Kredensial di test adalah string dummy yang tidak valid.
5. **Gagal eksplisit diuji.** Setiap fitur scaffold punya test yang memastikan error
   `NotImplemented`, bukan sukses palsu.

## 2. Perintah

```bash
cargo test --workspace
cargo test --workspace --all-features
cargo test -p ohmyhack-session --features sqlite
cargo test -p ohmyhack-policy
cargo test -p ohmyhack-executor
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo doc --workspace --no-deps
```

Urutan yang disarankan sebelum PR: `fmt`, `clippy`, `test`, `doc`.

## 3. Sebaran test

| Crate | Jumlah | Fokus |
| --- | --- | --- |
| `ohmyhack-core` | 22 | ID, message, tool, config roundtrip/validasi |
| `ohmyhack-policy` | 22 | matriks mode, containment, sensitive paths, symlink |
| `ohmyhack-executor` | 33 | boundary, filesystem, process, env, output, timeout |
| `ohmyhack-workspace` | 18 | discovery, scan, gitignore, languages, manifests, git |
| `ohmyhack-session` | 10 (+7 dengan fitur SQLite) | in-memory + SQLite invariant |
| `ohmyhack-tools` | 21 | registry, schema validation, 3 builtin nyata |
| `ohmyhack-provider` | 13 | mock ordering, registry, scaffold fail-closed |
| `ohmyhack-context` | 22 | budget, compaction, assembler, relevance |
| `ohmyhack-agent` | 14 | state machine, prepare, error propagation |
| `ohmyhack-mcp` | 12 | config, namespacing, discovery |
| `ohmyhack-tui` | 7 | key handling, transcript bounds |
| **Total default** | **194** | |
| **Total all features** | **201** | Termasuk 7 test tambahan untuk backend SQLite |

Angka ini adalah snapshot; jumlah aktual dapat bertambah. Jangan menulis angka test ke dokumentasi
tanpa menjalankan `cargo test` terlebih dahulu.

## 4. Test keamanan yang wajib ada

### Policy

- path traversal (`../`, absolute path, prefix mirip root),
- symlink ke luar workspace,
- credential path (`.env`, `.ssh/id_rsa`, `*.pem`) ditolak di semua mode,
- `auto_approve` tetap menolak escape dan sensitive path,
- `read_only` menolak write/shell/network,
- network ditolak saat `allow_network = false`.

### Executor

- resolve path menolak komponen symlink,
- write atomik tidak meninggalkan file parsial,
- output melebihi cap dipotong dan ditandai,
- timeout membunuh proses,
- environment child hanya berisi allowlist,
- program relatif ditolak.

### Tools

- stub mengembalikan `NotImplemented`,
- schema validation menolak field tambahan dan tipe salah,
- timeout dan cancellation,
- tool read-only tidak bisa menulis.

### Agent

- transisi ilegal ditolak,
- `max_iterations` dan `max_tool_calls` dihormati tanpa menaikkan counter,
- `prepare` menolak session milik workspace lain,
- audit event ditulis sebelum state `AwaitingModel`.

## 5. Fixture

- Filesystem: `tempfile::tempdir()` + file kecil.
- Workspace: `Cargo.toml`, `src/lib.rs`, `tests/*.rs`, `README.md`, `.gitignore`, `node_modules`,
  `.hidden`, `.git/HEAD`.
- Provider: `MockProvider` dengan respons antrian; fixture JSON untuk adapter HTTP (Phase 1).
- Session: SQLite in-memory (`sqlite::memory:`) atau file temp.
- CLI: belum ada integration test dengan `assert_cmd`; direncanakan di Phase 1.

Jangan memakai repository `ohmyhack` sendiri sebagai fixture scan karena hasilnya berubah saat kode
berubah.

## 6. Test yang tidak dijalankan di CI default

- Live provider calls (butuh kredensial dan network).
- Sandbox kernel (Landlock/seccomp) — Phase 3.
- Benchmark performa.
- Fuzzing (Phase 6).

Test tersebut harus di-gate oleh env var dan tidak boleh membuat CI gagal tanpa kredensial.

## 7. Debugging

```bash
RUST_LOG=ohmyhack=debug cargo test -p ohmyhack-agent -- --nocapture
RUST_BACKTRACE=1 cargo test -p ohmyhack-executor process
```

Untuk test yang menggantung, periksa timeout proses dan `CancellationToken`. Untuk kegagalan
platform, jalankan test yang sama di Linux dan macOS; path separator berbeda.

## 8. CI

`.github/workflows/ci.yml` menjalankan:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo test --workspace --all-features`
5. `cargo doc --workspace --no-deps`

`.github/workflows/security.yml` menjalankan `cargo audit` dan `cargo deny` (bila tersedia).
Workflow release ada di `.github/workflows/release.yml` dan hanya membuat artefak, bukan publish
otomatis tanpa tag.
