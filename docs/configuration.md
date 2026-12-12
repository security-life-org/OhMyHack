# Configuration

## Izin request provider

Request model diblokir secara default, termasuk ke Ollama lokal. Untuk mengaktifkan `run --live`, prompt chat, tes koneksi wizard, dan `workflow run --confirm`, tambahkan `allow_provider_requests = true` di bagian `[security]` yang sudah ada, lalu buka ulang chat. `workflow run --preview` tetap offline. Gunakan hanya provider tepercaya. `allow_network` tetap mengatur policy jaringan untuk tool, bukan request provider; keduanya independen. Pemilihan provider dan panduan setup tetap bisa dibuka tanpa mengirim request.

## Migrasi dari ohmycode

Binary baru bernama `ohmyhack`. Jika menggunakan `OHMYCODE_CONFIG`, `OHMYCODE_DATA_DIR`, atau `OHMYCODE_REDUCED_MOTION`, ganti prefix-nya menjadi `OHMYHACK_`. Environment variable API key provider tetap sama.

Config dan database lama tidak dipindahkan otomatis. Gunakan `ohmyhack --config /path/ke/config-lama.toml` untuk tetap memakai konfigurasi lama, atau salin config ke `~/.config/ohmyhack/config.toml` (sesuaikan jika memakai XDG). Untuk mempertahankan sesi SQLite, arahkan `[storage].path` ke database lama sebelum menjalankan build dengan fitur `sqlite`. Jangan menyalin file database saja ketika masih ada koneksi aktif atau WAL.

Konfigurasi `ohmyhack` adalah TOML, diedit manusia, dan **tidak berisi secret**. API key selalu
dirujuk melalui nama environment variable.

## 1. Lokasi file

Urutan resolusi:

1. `--config <PATH>` (eksplisit; file hilang = error),
2. `OHMYHACK_CONFIG` (path lengkap),
3. `$XDG_CONFIG_HOME/ohmyhack/config.toml`,
4. `~/.config/ohmyhack/config.toml`.

Jika tidak ada file dan tidak ada path eksplisit, built-in default dipakai. `ohmyhack config path`
menampilkan path yang dipakai dan apakah file-nya ada.

File yang ditulis oleh `ohmyhack init` mendapat permission `0600` di Unix.

## 2. Environment variables

| Variable | Fungsi |
| --- | --- |
| `OHMYHACK_CONFIG` | override path config |
| `OHMYHACK_DATA_DIR` | override lokasi database |
| `XDG_CONFIG_HOME` | basis path config |
| `XDG_DATA_HOME` | basis path data |
| `ANTHROPIC_API_KEY` | kredensial Anthropic |
| `OPENAI_API_KEY` | kredensial OpenAI |
| `GEMINI_API_KEY` | kredensial Google |
| `RUST_LOG` | filter `tracing` (mis. `ohmyhack=debug`) |

Provider lokal (`ollama`, `vllm`, `openai_compatible`) tidak membutuhkan API key. Nilai key tidak
pernah ditulis ke config, session, atau output `doctor`; hanya status present/missing.

## 3. Skema lengkap

`deny_unknown_fields` aktif di semua section: typo menghasilkan error parse, bukan diabaikan.

### `[general]`

| Field | Tipe | Default | Catatan |
| --- | --- | --- | --- |
| `default_provider` | string | `"anthropic"` | harus ada di `[providers.*]` dan enabled |
| `default_model` | string | `"claude-sonnet"` | model default bila provider tidak menentukan |
| `interface` | `"cli"` \| `"tui"` | `"tui"` | preferensi antarmuka |
| `max_iterations` | integer | `30` | > 0; > 500 menghasilkan warning |

### `[agent]`

| Field | Tipe | Default | Catatan |
| --- | --- | --- | --- |
| `max_tool_calls` | integer | `100` | > 0 |
| `max_execution_seconds` | integer | `1800` | > 0 |
| `context_budget` | integer | `64000` | token; minimum 1024; > 4M warning |

### `[security]`

| Field | Tipe | Default | Catatan |
| --- | --- | --- | --- |
| `default_policy` | `"read_only"` \| `"interactive"` \| `"auto_approve"` | `"interactive"` | `auto_approve` menghasilkan warning |
| `workspace_only` | bool | `true` | `false` menghasilkan warning |
| `allow_network` | bool | `false` | `true` menghasilkan warning |
| `allow_external_filesystem` | bool | `false` | `true` menghasilkan warning |
| `require_approval_for_writes` | bool | `true` | `false` menghasilkan warning |
| `require_approval_for_shell` | bool | `true` | `false` menghasilkan warning |
| `require_approval_for_tests` | bool | `true` | |

Catatan: `workspace_only = false` saja tidak cukup untuk akses eksternal; `allow_external_filesystem`
juga harus `true`. Bahkan saat keduanya `true`, akses eksternal tetap meminta approval.

### `[execution]`

| Field | Tipe | Default | Catatan |
| --- | --- | --- | --- |
| `default_timeout` | integer (detik) | `120` | > 0 |
| `max_output_bytes` | integer | `1048576` | minimum 1024; per stream |
| `max_concurrent_processes` | integer | `4` | > 0; > 64 warning |

### `[providers.<name>]`

`<name>` adalah id yang dipakai `--provider` dan `general.default_provider`.

| Field | Tipe | Wajib | Catatan |
| --- | --- | --- | --- |
| `kind` | enum | ya | `anthropic`, `openai`, `google`, `ollama`, `openai_compatible`, `vllm` |
| `enabled` | bool | tidak (default `true`) | provider disabled tidak dipakai |
| `base_url` | string | tidak | harus `http://` atau `https://` |
| `api_key_env` | string | tidak | nama env var; default sesuai `kind` |
| `default_model` | string | tidak | model default provider ini |

### `[storage]`

| Field | Tipe | Default | Catatan |
| --- | --- | --- | --- |
| `backend` | `"sqlite"` \| `"memory"` | `"sqlite"` | build tanpa feature `sqlite` selalu memakai memory |
| `path` | string | `"~/.local/share/ohmyhack/ohmyhack.db"` | `~` diekspansi; permission parent dibuat saat connect |

## 4. Contoh: config minimal

```toml
[general]
default_provider = "ollama"
default_model = "qwen3-coder"

[security]
default_policy = "interactive"

[providers.ollama]
kind = "ollama"
base_url = "http://127.0.0.1:11434"
default_model = "qwen3-coder"
```

Provider lain memakai default yang aman. Tidak ada API key di file ini.

## 5. Contoh: config untuk audit read-only

```toml
[general]
default_provider = "anthropic"
default_model = "claude-sonnet"
max_iterations = 10

[agent]
max_tool_calls = 20
max_execution_seconds = 300
context_budget = 32000

[security]
default_policy = "read_only"
workspace_only = true
allow_network = false
allow_external_filesystem = false

[execution]
default_timeout = 30
max_output_bytes = 262144
max_concurrent_processes = 2

[providers.anthropic]
kind = "anthropic"
base_url = "https://api.anthropic.com"
api_key_env = "ANTHROPIC_API_KEY"
default_model = "claude-sonnet"
```

## 6. Template

`ohmyhack init` menulis template lengkap dengan komentar. `ohmyhack config template` mencetaknya ke
stdout tanpa menulis file. `ohmyhack init --dry-run` menunjukkan path dan isi template.

Template default (diringkas) mencakup provider Anthropic, OpenAI, Google, dan Ollama, semuanya
`enabled = true` dengan `base_url` resmi. Provider dengan kredensial yang belum diset tetap muncul di
`doctor` dengan status "credential missing".

## 7. Validasi

`ohmyhack config validate` menjalankan aturan berikut:

**Error** (membuat perintah menolak berjalan):

- `default_provider` kosong, tidak punya entry, atau disabled,
- `max_iterations`, `max_tool_calls`, `max_execution_seconds`, `default_timeout`,
  `max_concurrent_processes` bernilai 0,
- `context_budget < 1024`,
- `max_output_bytes < 1024`,
- `base_url` tidak diawali `http://`/`https://`,
- `api_key_env` kosong,
- tidak ada provider enabled,
- `storage.path` kosong.

**Warning**:

- `default_model` kosong,
- limit sangat tinggi,
- `auto_approve`,
- `workspace_only = false`,
- `allow_network = true`,
- `allow_external_filesystem = true`,
- approval write/shell dimatikan,
- storage path relatif (selain `~`),
- provider cloud tanpa `base_url`.

Exit code `4`/`3` tidak dipakai untuk warning; warning hanya dilaporkan. Error validasi membuat
perintah mengembalikan exit code `1` (atau `3` untuk error config saat load/parse).

## 8. Mengubah nilai

```bash
ohmyhack config set-policy read_only
ohmyhack model set qwen3-coder
```

Helper ini menulis ulang file melalui `toml::Value`, sehingga **komentar hilang**. Untuk config yang
banyak komentar, edit manual dan jalankan `config validate`.

## 9. Keamanan file

- `init` dan update helper menulis dengan `0600` di Unix.
- Jangan menaruh token di `base_url` atau `api_key_env`.
- `doctor` tidak pernah mencetak nilai environment; hanya "present"/"missing".
- Jika config dibagikan, pastikan tidak ada path yang mengarah ke direktori kredensial pengguna.
