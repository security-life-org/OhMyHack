# Tool development

Panduan menambahkan tool. Tool adalah satu-satunya jalur model untuk menyentuh filesystem atau
proses, jadi kontraknya sengaja ketat.

## 1. Kontrak

```rust
#[async_trait]
pub trait Tool: Send + Sync {
    fn definition(&self) -> ToolDefinition;
    async fn execute(&self, input: Value, context: ToolContext) -> Result<ToolOutput, ToolError>;
}
```

`ToolContext` berisi:

- `session_id: SessionId`,
- `filesystem: Arc<FileSystem>` — facade workspace yang sudah dibatasi,
- `cancel: CancellationToken`.

Tool **tidak** menerima path absolut arbitrer, string shell, API key, atau akses environment global.

## 2. Aturan wajib

1. **Jangan memberi izin sendiri.** Tool tidak memanggil policy dan tidak membaca
   `SecurityConfig`. Pemanggil (agent) mengevaluasi policy sebelum `execute`.
2. **Gunakan `context.filesystem`.** Jangan memakai `std::fs` langsung; facade menegakkan
   containment, batas ukuran, dan penolakan symlink.
3. **Validasi input.** Registry memvalidasi subset schema sebelum eksekusi, tetapi tool tetap harus
   menolak nilai yang tidak masuk akal (path kosong, offset negatif, limit terlalu besar).
4. **Hormati cancellation.** Operasi panjang harus mengecek `context.cancel`.
5. **Batasi output.** Gunakan `max_output_bytes` pada definisi dan tandai `truncated` di metadata.
6. **Jangan `panic!`/`unwrap()` pada input eksternal.** Kembalikan `ToolError`.
7. **Tanpa `unsafe`.** Workspace lint melarangnya.
8. **Jangan menulis secret ke output.** Redaksi path sensitif dan nilai environment.

## 3. Definisi tool

```rust
ToolDefinition::new(
    "read_file",
    "Read a UTF-8 file inside the workspace.",
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path" },
            "max_bytes": { "type": "integer", "minimum": 1 }
        },
        "required": ["path"],
        "additionalProperties": false
    }),
    ToolCategory::Filesystem,
)
.requiring([PermissionKind::ReadFilesystem])
.with_timeout_ms(10_000)
```

Schema yang didukung validator Phase 0: `type` (`object`, `array`, `string`, `integer`, `number`,
`boolean`), `required`, `additionalProperties: false`. Nested object validation belum ada; jangan
mengandalkan schema untuk validasi mendalam.

`timeout_ms` adalah default per tool; registry memakai `default_timeout` bila `None`. Timeout
registry membungkus eksekusi dan mengembalikan `ToolError::Timeout`.

## 4. Implementasi

Contoh tool read-only:

```rust
#[derive(Debug)]
pub struct ReadFileTool;

#[async_trait]
impl Tool for ReadFileTool {
    fn definition(&self) -> ToolDefinition { /* ... */ }

    async fn execute(&self, input: Value, context: ToolContext)
        -> Result<ToolOutput, ToolError>
    {
        let path = input.get("path").and_then(Value::as_str)
            .ok_or_else(|| ToolError::invalid_arguments("read_file", "path is required"))?;
        let read = context.filesystem.read_text(Path::new(path), None)
            .map_err(|error| ToolError::execution("read_file", error))?;
        Ok(ToolOutput::text(read.content)
            .with_metadata(json!({ "truncated": read.truncated, "bytes": read.bytes_read })))
    }
}
```

Perhatikan:

- `FileSystem` mengembalikan `ReadOutcome` dengan `content`, `bytes_read`, `truncated`.
- Error executor dibungkus menjadi `ToolError` dengan nama tool, bukan diteruskan mentah.
- Metadata memakai field yang stabil karena dapat muncul di UI.

## 5. Registrasi

```rust
let mut registry = ToolRegistry::new();
registry.register(Arc::new(ReadFileTool))?;
registry.register_stub(definition)?; // untuk tool yang belum ada
```

Aturan registry:

- nama unik; duplikat ditolak (`RegistryError::Duplicate`),
- stub hanya menyimpan definisi; eksekusi menghasilkan `ToolError::NotImplemented`,
- `list()` mengembalikan `ToolInfo { definition, implemented }` untuk UI/CLI,
- `definitions()` mengembalikan schema untuk provider.

`builtin_registry()` mengembalikan 14 tool: 3 implemented, 11 stub. Menambah tool baru berarti
menambah definisi ke katalog dan (bila siap) implementasi.

## 6. Tool yang mengubah state

Untuk `write_file`, `edit_file`, `delete_file`, dan tool shell:

1. Definisikan permission yang sesuai.
2. Pastikan operasi bersifat atomik bila memungkinkan (write ke temp + rename di direktori yang
   sama).
3. Jangan mengikuti symlink.
4. Untuk shell, gunakan `ProcessExecutor` dengan program absolut + argumen array; jangan pernah
   membangun string shell.
5. Kembalikan ringkasan yang dapat diaudit: path relatif, ukuran, hash opsional.
6. Jangan menulis di luar workspace meskipun input meminta.

Tool shell/test/git harus memiliki timeout eksplisit dan output cap.

## 7. Testing

Minimal test per tool:

1. happy path di workspace temporer,
2. input tidak valid (field hilang, tipe salah, path traversal),
3. path di luar workspace ditolak,
4. symlink ditolak,
5. output melebihi cap ditandai `truncated`,
6. cancellation (untuk operasi panjang).

Gunakan `tempfile::tempdir()` dan `WorkspaceRoot::open`. Jangan memakai repository nyata atau
network.

Test registry:

- eksekusi tool stub → `NotImplemented`,
- argumen tidak sesuai schema → `InvalidArguments`,
- timeout → `Timeout`,
- cancellation → `Cancelled`.

## 8. Checklist review

- [ ] Definisi punya deskripsi yang jelas dan schema `additionalProperties: false`.
- [ ] Permission dideklarasikan, bukan diasumsikan.
- [ ] Tidak ada akses filesystem/network langsung di luar facade.
- [ ] Tidak ada `unwrap()` pada input model.
- [ ] Output dibatasi dan metadata menandai truncation.
- [ ] Error memakai `ToolError`, bukan string bebas.
- [ ] Test mencakup path escape dan symlink.
- [ ] Dokumentasi status diperbarui di `docs/plan.md`.
