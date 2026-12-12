# CLI reference

Binary: `ohmyhack` (crate `ohmyhack-cli`). Juga tersedia binary terpisah `ohmyhack-tui`.

## 1. Global options

| Flag | Nilai | Arti |
| --- | --- | --- |
| `--config <PATH>` | path | file config eksplisit; hilang = error |
| `--workspace <PATH>` | path | workspace; default current directory |
| `--json` | flag | keluaran JSON ke stdout; error juga JSON |
| `--quiet` | flag | senyapkan output manusia (tidak bisa digabung `--json`) |
| `--verbose` | flag | diagnostik tambahan ke stderr |
| `-h, --help` | flag | bantuan |
| `-V, --version` | flag | versi |

Semua flag global dapat diletakkan sebelum atau sesudah subcommand (kecuali `--help`/`--version`
yang mengikuti clap).

## 2. Exit codes

| Code | Arti |
| --- | --- |
| `0` | sukses |
| `1` | kegagalan umum (IO, session, workspace, config runtime) |
| `2` | kesalahan penggunaan (argumen/path) |
| `3` | error config saat load/parse eksplisit |
| `4` | error policy |
| `5` | fitur belum diimplementasikan (`NotImplemented`) |

`config validate` dengan error mengembalikan `1` setelah mencetak daftar issue.

## 3. Commands

### `ohmyhack init`

Menulis template config ke path yang diresolusi.

| Flag | Arti |
| --- | --- |
| `--force` | timpa file yang ada |
| `--dry-run` | cetak path + template, tidak menulis |

JSON: `{ "path", "written", "secrets_in_file", "api_keys" }` atau `{ "path", "template", "written": false }`.

### `ohmyhack chat`

Membuka TUI agent di terminal interaktif. Prompt dapat mengirim context workspace ke provider dan meminta tool. `/help`, `/clear`, dan `/quit` ditangani lokal. Pada entry point agent saat ini, entri lain yang terlihat di menu dapat diteruskan sebagai prompt. Untuk setup provider gunakan konfigurasi TOML; untuk review lampiran gunakan `run --live --preview` atau `run --live --confirm`.

### `ohmyhack search KEYWORD`

Cari substring pada path file workspace tanpa membedakan huruf besar/kecil. Pencarian berjalan offline, mengikuti aturan ignore scanner dan policy, serta tidak mencari isi file. Hasil diurutkan dan dibatasi 50 path; `--json` menghasilkan `paths` dan `truncated`. Pilih path yang relevan untuk `run --live --file PATH`.

### `ohmyhack plan PROFILE`

Tampilkan rencana offline untuk `planner`, `pentest`, `red-team`, `exploit-development`, `code-review`, `findings-triage`, dan `red-team-tabletop`. Setiap profil memuat stage, bukti yang dikumpulkan, exit criteria, serta persyaratan otorisasi. `--objective` dan `--scope` menambahkan konteks ke rencana; `--prompt` juga mencetak prompt model yang persis (tetap tidak dikirim). Perintah ini tidak memanggil provider, menjalankan tool, atau menguji target. Dengan `--json`, output memuat `profile`, `execution: "none"`, `authorization`, dan `stages`.

### `ohmyhack workflow list|show|run`

`workflow list` menampilkan katalog workflow. `workflow show PROFILE [--objective TEXT] [--scope TEXT]` mencetak rencana dan prompt model secara offline. `workflow run PROFILE --objective TEXT [--scope TEXT]` membutuhkan salah satu dari:

| Flag | Arti |
| --- | --- |
| `--preview` | tampilkan provider, model, dan prompt lengkap tanpa API key, izin request, atau koneksi |
| `--confirm` | tampilkan prompt yang sama ke terminal, minta `yes`, lalu kirim satu request teks ke provider |

`--confirm` memerlukan `security.allow_provider_requests = true` dan terminal interaktif. Selain jawaban `yes`, tidak ada yang dikirim. Provider dapat diganti dengan `--provider NAME`. Workflow tidak menjalankan tool, tidak menyentuh target, dan tidak menulis file; satu-satunya efek jaringan adalah request provider teks. Profil `exploit-development` dibatasi untuk lab terisolasi yang diotorisasi: prompt meminta desain PoC, triage, mitigasi, dan verifikasi, bukan exploit atau payload siap pakai.

Contoh:

```bash
ohmyhack plan pentest --objective "assess the staging app" --scope "10.0.0.0/24"
ohmyhack workflow run pentest --objective "assess the staging app" --preview
ohmyhack workflow run pentest --objective "assess the staging app" --confirm
```

### `ohmyhack engagement init|list|show|accept|approve|revoke|check|log`

Registry otorisasi per workspace. State disimpan di `.ohmyhack/engagements/<id>.toml` dengan mode `0600`, direktori `0700`, dan ledger append-only di `.ohmyhack/audit/ledger.jsonl`. Perintah ini **tidak pernah** menghubungi target, menjalankan tool, atau mengeksekusi aksi; `check` hanya mengevaluasi policy dan mencatat keputusan.

| Subcommand | Arti |
| --- | --- |
| `init` | membuat definisi engagement yang masih inert; wajib `--target`, `--authorization-ref`, `--operator`, window RFC 3339, dan obligations |
| `list` | daftar engagement beserta status acceptance |
| `show ID` | statement lengkap, scope, obligations, dan SHA-256 acceptance |
| `accept ID` | menampilkan statement lalu meminta `yes`; hanya berjalan di terminal interaktif |
| `approve ID --kind KIND --target TARGET` | memberi token single-use untuk aksi `validate`/`intrusive`; `--ttl` 60–3600 detik |
| `revoke ID TOKEN` | mencabut token yang belum dipakai; token yang sudah dipakai tidak dapat dicabut |
| `check ID --kind KIND --target TARGET [--approval TOKEN]` | mengevaluasi acceptance, window, exclusion, scope, dan token; `action.allowed`/`action.denied` masuk ledger |
| `log [--limit N] [--verify]` | membaca ulang dan memverifikasi seluruh hash chain sebelum menampilkan entri |

Scope memakai bentuk `domain:VALUE`, `ip:VALUE`, atau `cidr:VALUE`. Pencocokan domain **exact** (tanpa subdomain atau wildcard), exclusion selalu menang, dan CIDR `/0` ditolak. `observe` diizinkan tanpa approval; `validate` dan `intrusive` memerlukan approval token yang terikat ke engagement, kind, target/origin, method, dan masa berlaku. Token hanya dapat dipakai sekali dan langsung tercatat `approval.used`.

Contoh:

```bash
ohmyhack engagement init --id lab-a --name "Lab A" \
  --authorization-ref LAB-2026-01 --operator operator \
  --not-before 2026-12-01T00:00:00Z --not-after 2026-12-31T23:59:59Z \
  --data-handling "Keep evidence in the lab volume." \
  --stop-criteria "Stop on unexpected production traffic." \
  --emergency-contact lab@example.com \
  --target domain:lab.example.com --target cidr:10.10.0.0/24 \
  --exclude domain:prod.example.com --allow observe --allow validate
ohmyhack engagement accept lab-a
ohmyhack engagement approve lab-a --kind validate --target https://lab.example.com --method GET --ttl 300
ohmyhack engagement check lab-a --kind validate --target https://lab.example.com --method GET --approval TOKEN
ohmyhack engagement revoke lab-a TOKEN
ohmyhack engagement log --verify
```

`accept` dan `approve` menolak `--json`, mode quiet, stdin/stderr non-TTY, dan jawaban selain `yes`. Kegagalan acceptance, scope, window, exclusion, atau approval memakai exit code `4` (policy); argumen/ID tidak valid memakai `2`. Ledger yang rusak atau hash chain tidak cocok juga `4`, dan penulisan baru ditolak sampai chain valid.

### `ohmyhack run [PROMPT]...`

`--history PATH` menyimpan dan memutar ulang percakapan teks secara opt-in. Gunakan path yang sama pada run berikutnya, dengan provider, endpoint, dan model yang sama. Riwayat disimpan sebagai teks lokal, bukan terenkripsi; jangan gunakan untuk data sensitif. `--confirm` menampilkan pesan lama yang akan dikirim ulang. Riwayat tidak dapat digabung dengan `--file` atau `--preview` dan belum tersedia di TUI.

Pengiriman lampiran meminta konfirmasi secara default. Untuk skrip, `--approve-files` menyatakan persetujuan eksplisit tanpa preview.

Tambahkan `--preview` ke `run --live` untuk meninjau provider, model, dan isi prompt lengkap termasuk file pilihan. Preview berjalan offline, tanpa API key maupun izin request provider. Gunakan `--json` untuk membaca nilai prompt tanpa sanitasi tampilan terminal. Preview tidak mengunci snapshot: run terpisah tanpa `--preview` membaca ulang file. Untuk meninjau dan mengirim snapshot yang sama dalam satu proses, gunakan `run --live --confirm` dari terminal interaktif. Hanya jawaban `yes` yang mengirim request; izin provider tetap wajib aktif. Jangan membagikan output preview jika berisi data sensitif.

```bash
ohmyhack run --live --preview --provider ollama --file src/auth.rs "Review kontrol akses"
```

Menjalankan agent loop penuh: buat/muat session, simpan prompt, scan workspace, rakit context,
tulis audit, lalu iterasi provider ⇄ tool sampai jawaban final, batas iterasi/tool-call tercapai,
timeout, atau cancel. Setiap tool call dievaluasi policy; yang butuh approval meminta `yes` di
TTY (`DenyAllGate` untuk non-interaktif). Denial dan penolakan approval menjadi error tool result
untuk model, bukan eksekusi. Retry/backoff + circuit breaker melindungi provider call; tidak ada
prompt, isi file, atau kredensial di log.

| Flag | Arti |
| --- | --- |
| `--session <ID>` | lanjutkan session yang ada |
| `--show-context` | cetak pesan context yang dirakit secara offline |
| `--live` | kirim hanya prompt ke provider dan tampilkan jawaban; tidak bisa digabung dengan `--show-context` atau `--session` |
| `--provider NAME` | pilih entri `[providers.NAME]` untuk satu live run; default-nya `general.default_provider` |

Contoh: `ohmyhack --json run --live --provider ollama "Jelaskan ownership di Rust"`. Mode ini tidak menjalankan tool atau menyimpan sesi. Isi repo tidak dikirim kecuali Anda memilih file secara eksplisit dengan `--file PATH` (dapat diulang, maksimal 8 file UTF-8 masing-masing 8 KiB). Path harus relatif terhadap workspace dan lolos policy. Tinjau isi file sebelum mengirimnya ke provider; pengecekan path bukan pemindai secret. Lihat [contoh provider](../examples/providers/README.md) untuk setup model dan endpoint custom.

Prompt adalah semua argumen posisional yang digabung dengan spasi. Contoh:

```bash
ohmyhack run "explain the authentication flow"
ohmyhack --workspace ~/src/app run --show-context "summarize the repo"
```

JSON: session id, workspace, provider, model, `files_scanned`, `scan_truncated`,
`estimated_tokens`, `context_messages`, `dropped_messages`, `phase`, `sessions_persist`,
lalu hasil run: `status`, `iterations`, `tool_calls`, `usage`, `final_message`.

### `ohmyhack doctor`

Diagnostik lingkungan: versi, OS/arch, path config, validasi config, workspace, policy engine, jumlah
tool, provider + status kredensial, storage, dan status feature SQLite.

Tidak pernah mencetak nilai secret.

### `ohmyhack provider list`

Menampilkan semua provider: kind, enabled, default model, base URL, nama env kredensial, status
kredensial, dan status transport (implemented/stub).

JSON: `{ "providers": [...] }`.

### `ohmyhack provider show <NAME>`

Detail satu provider. Nama tidak dikenal = exit `2`.

### `ohmyhack findings review PATH` / `ohmyhack findings export PATH`

Tinjau laporan JSON lokal yang disiapkan analis, atau ekspor dengan `--format markdown` (default) atau `--format json`. Perintah tidak menghubungi provider, menjalankan tool, atau memverifikasi bukti. Redaksi data sensitif sebelum ekspor.

### `ohmyhack provider test <NAME>`

Menguji text completion dengan prompt dummy `Reply with OK.` memakai adapter dan konfigurasi yang sama dengan `run --live`. Perlu `security.allow_provider_requests = true`. Tidak mengirim file atau data workspace.

### `ohmyhack model list`

Daftar provider dan model default, menandai provider yang dipilih (`*`).

### `ohmyhack model set <MODEL>`

Menulis `general.default_model` ke config dan memverifikasi hasil parse ulang. Memberi warning bahwa
transport provider masih stub.

### `ohmyhack config path`

Cetak path config yang diresolusi dan status keberadaannya. JSON: `{ "path", "exists", "explicit" }`.

### `ohmyhack config show`

Cetak config efektif sebagai TOML (atau JSON bila `--json`), dengan komentar sumber.

### `ohmyhack config validate`

Jalankan validasi semantik. Cetak setiap issue (`error`/`warning`) dan ringkasan. Error → exit `1`.

JSON: `{ "valid", "errors", "warnings", "path", "issues" }`.

### `ohmyhack config set-policy <MODE>`

Nilai: `read-only`, `interactive`, `auto-approve` (clap value enum, juga menerima
`read_only`/`auto_approve`). Menulis `security.default_policy` dan memverifikasi roundtrip.

### `ohmyhack config template`

Cetak template default ke stdout tanpa menulis file.

### `ohmyhack session list [--limit N]`

Daftar session dari store. Default `20`.

Build tanpa feature `sqlite` memakai `InMemoryStore`, sehingga selalu kosong dan perintah menjelaskan
bahwa session tidak persisten.

### `ohmyhack session show <ID>`

Detail session, pesan, dan audit event. Tanpa `sqlite`, ID apa pun tidak ditemukan (exit `2`) dengan
penjelasan yang sama.

### `ohmyhack tools list`

Daftar 14 tool bawaan: status (`ready`/`stub`), kategori, deskripsi.

JSON: `{ "count", "implemented", "stubs", "tools": [...] }`.

### `ohmyhack tools info <NAME>`

Detail definisi: deskripsi, kategori, permission, timeout, max output, input schema (pretty JSON).

### `ohmyhack security audit`

Audit read-only:

1. scan workspace (termasuk hidden files) dan klasifikasikan path sensitif,
2. tampilkan temuan config yang menyentuh `security.*`/`providers.*`,
3. jalankan probe policy: read, write, credential read, traversal, shell, network,
4. cetak catatan bahwa sandbox kernel belum ada.

JSON: `{ "workspace", "policy_mode", "files_scanned", "scan_truncated", "sensitive_paths",
"config_findings", "probes" }`.

## 4. Contoh alur

```bash
# 1. setup
ohmyhack init
ohmyhack config validate
ohmyhack doctor

# 2. inspeksi
ohmyhack tools list
ohmyhack security audit

# 3. preparation
ohmyhack --workspace . run --show-context "where is auth implemented?"

# 4. config
ohmyhack config set-policy read_only
ohmyhack model list

# 5. output mesin
ohmyhack --json tools list | jq '.implemented'
```

## 5. Catatan perilaku

- `--json` mengganti output manusia; error tetap JSON dan tetap memakai exit code yang sama.
- `--quiet` menyenyapkan stdout manusia; warning kritis tetap ke stderr kecuali `--quiet`.
- Path workspace di-canonicalize; symlink ke workspace lain akan dianggap workspace hasil resolusi.
- `chat` menolak berjalan tanpa TTY alih-alih menggantung.
- Semua perintah yang menulis config memverifikasi ulang file hasil tulis.
