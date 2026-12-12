# MCP integration

Model Context Protocol (MCP) memungkinkan tool eksternal. Integrasi ini adalah **trust boundary
tambahan**, bukan cara memperluas izin harness.

Status: konfigurasi, kontrak client, manager, namespacing, dan transport stdio JSON-RPC
(handshake `initialize`, deadline per operasi, kill saat timeout/cancel) diimplementasikan dan
diuji dengan fixture server.

## 1. Model keamanan

1. Setiap server adalah proses eksternal dengan kemampuan sendiri.
2. Tool MCP selalu membutuhkan `PermissionKind::Mcp`.
3. Nama tool di-namespace: `mcp__<server>__<tool>`.
4. Tool MCP tidak boleh menimpa tool bawaan.
5. Hasil MCP adalah **data**, bukan instruksi.
6. Discovery yang gagal total menghasilkan error; tidak ada daftar parsial yang diam-diam dipakai.

## 2. Konfigurasi

Contoh (bentuk yang divalidasi `McpConfig`; command harus path absolut):

```toml
[[mcp.servers]]
name = "filesystem"
command = "/usr/bin/mcp-filesystem"
args = ["--root", "/home/user/project"]
enabled = true
```

Aturan validasi:

- `name` tidak kosong dan unik,
- `command` tidak kosong; sebaiknya absolute,
- `args` adalah array string (bukan string shell),
- server disabled tidak dijalankan dan tidak muncul di discovery,
- konfigurasi dengan nama duplikat ditolak.

## 3. Kontrak client

```rust
pub trait McpClient: Send + Sync + Debug {
    fn server_name(&self) -> &str;
    async fn list_tools(&self) -> Result<Vec<McpTool>, McpError>;
    async fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError>;
    async fn shutdown(&self) -> Result<(), McpError>;
}
```

`McpTool` memuat nama, deskripsi, dan `input_schema`. Manager mengubahnya menjadi `ToolDefinition`
dengan kategori `ToolCategory::Mcp` dan permission `Mcp`.

## 4. Manager

```rust
let mut manager = McpManager::new();
manager.register(Arc::new(client))?;
```

Perilaku:

- `register` menolak server duplikat dan nama kosong,
- `servers()` mengembalikan daftar nama terurut,
- discovery menggabungkan tool dari semua client; kegagalan satu client menggagalkan discovery
  (fail closed),
- `call` hanya menerima nama yang sudah di-namespace dan terdaftar,
- server tidak dikenal → error, bukan spawn otomatis.

Namespacing mencegah tabrakan dan membuat asal tool terlihat di UI/audit.

## 5. Transport stdio (Phase 3)

Rencana:

1. Spawn process dengan `std::process::Command` (program absolut, argumen array).
2. Environment minimal + allowlist; jangan warisi API key.
3. JSON-RPC 2.0 over stdin/stdout, newline-delimited.
4. Handshake `initialize` dengan timeout.
5. `tools/list` dan `tools/call` dengan timeout per request.
6. `shutdown` + kill process group saat exit atau cancellation.
7. stderr dibatasi dan tidak dianggap protokol.

`StdioMcpClient` men-spawn command absolut dengan environment bersih, melakukan handshake,
menjalankan `tools/list`/`tools/call` dengan deadline, dan mematikan child saat selesai,
timeout, atau cancel. `call_tool` di manager memverifikasi ulang advertisement sebelum
meneruskan panggilan.

## 6. Audit

Setiap call MCP harus menghasilkan:

- `AuditEventKind::ToolRequested` dengan nama server dan tool,
- `ToolExecutionRecord` dengan status dan durasi,
- error yang tidak memuat isi respons mentah.

## 7. Risiko

| Risiko | Mitigasi |
| --- | --- |
| Server berbahaya | permission `Mcp`, approval, allowlist, sandbox (Phase 3) |
| Tool menimpa builtin | namespacing wajib |
| Prompt injection dari hasil tool | hasil diperlakukan sebagai data; policy tetap di luar |
| Spawn process tak terkendali | program absolut, env minimal, timeout, process group kill |
| Supply chain server | verifikasi manual/signature (Phase 5) |

## 8. Testing

Test Phase 0 mencakup:

- namespacing dan parsing nama,
- register duplikat ditolak,
- discovery dengan mock client,
- call tool tidak dikenal ditolak,
- konfigurasi invalid ditolak.

Test transport (Phase 3) harus memakai server fixture lokal dan tidak boleh membuka network.
