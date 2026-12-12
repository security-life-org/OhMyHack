# Provider development

Panduan menambahkan adapter model. Kontraknya ada di `crates/ohmyhack-provider/src/traits.rs`.

## 1. Kontrak

```rust
#[async_trait]
pub trait LlmProvider: Send + Sync + Debug {
    fn id(&self) -> &str;
    fn kind(&self) -> ProviderKind;
    fn default_model(&self) -> &str;
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, ProviderError>;
    async fn stream(&self, request: CompletionRequest) -> Result<CompletionStream, ProviderError>;
    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError>;
}
```

Aturan:

1. **Stateless terhadap conversation.** Semua pesan dikirim per request. Boleh menyimpan connection
   pool, tidak boleh menyimpan state percakapan.
2. **Tidak mengeksekusi tool.** Adapter hanya mengubah `ResponseBlock::ToolUse` menjadi data.
3. **Tidak menyentuh policy.** Tidak ada akses ke `PolicyEngine` atau `ToolRegistry`.
4. **Fail closed.** Jika transport belum ada, kembalikan `ProviderError::NotImplemented`, bukan
   respons palsu.
5. **Jangan log secret.** Header dan API key tidak boleh muncul di `Debug`, error, atau tracing.

## 2. Tipe yang dinormalisasi

`CompletionRequest`: `model`, `messages: Vec<Message>`, `tools: Vec<ToolDefinition>`,
`max_tokens`, `temperature`.

`CompletionResponse`: `content: Vec<ResponseBlock>`, `finish_reason`, `usage: Option<TokenUsage>`,
`provider_request_id`, `model`.

`ResponseBlock`: `Text`, `Json`, `ToolUse { call }`.

`StreamEvent`: `Started`, `TextDelta`, `ToolCallDelta`, `Usage`, `Completed`, `Error` (lihat
`types.rs` untuk field persisnya).

`FinishReason`: `end_turn`, `tool_use`, `max_tokens`, `stop_sequence`, `content_filter`,
`other(String)`.

Normalisasi adalah tanggung jawab adapter. Jangan membocorkan tipe SDK vendor ke crate lain.

## 3. Error mapping

`ProviderError` memiliki varian untuk auth, rate limit, network, invalid response, timeout,
cancelled, not implemented, dan konfigurasi. Mapping yang disarankan:

| Kondisi | Varian |
| --- | --- |
| 401/403 | `Authentication` |
| 429 atau header retry-after | `RateLimited { retry_after }` |
| 5xx, koneksi putus | `Network` |
| body tidak sesuai schema | `InvalidResponse` |
| timeout lokal | `Timeout` |
| token cancellation | `Cancelled` |
| adapter belum ada | `NotImplemented` |

Jangan menyertakan body respons mentah di pesan error jika body dapat memuat prompt pengguna atau
secret. Sertakan status code dan request id.

## 4. Menambah adapter

Checklist:

1. Buat modul baru di `crates/ohmyhack-provider/src/<name>.rs`.
2. Implementasikan `LlmProvider`.
3. Tambahkan konstruktor yang menerima `base_url`, API key opsional, dan model default. API key
   harus berasal dari environment atau parameter, tidak pernah dari config file.
4. Daftarkan di `ProviderRegistry` atau factory yang dipakai CLI.
5. Tambahkan fixture JSON request/response dan test konversi tanpa jaringan.
6. Tambahkan test error mapping.
7. Perbarui `catalog.rs` bila kapabilitas provider berubah.

Contoh kerangka:

```rust
#[derive(Debug)]
pub struct MyProvider {
    base_url: String,
    api_key: Option<String>,
    model: String,
    client: reqwest::Client,
}

#[async_trait]
impl LlmProvider for MyProvider {
    fn id(&self) -> &str { "my-provider" }
    fn kind(&self) -> ProviderKind { ProviderKind::OpenAiCompatible }
    fn default_model(&self) -> &str { &self.model }

    async fn complete(&self, request: CompletionRequest)
        -> Result<CompletionResponse, ProviderError>
    {
        // 1. bangun body dari request (termasuk tool definitions)
        // 2. kirim dengan timeout + response cap
        // 3. map status/error (auth/rate-limit/timeout/invalid)
        // 4. parse menjadi ResponseBlock (teks + tool calls)
        todo!("adapter nyata")
    }
    // stream belum diimplementasikan; list_models memakai GET /models.
}
```

## 5. Testing tanpa jaringan

Gunakan `MockProvider` untuk test runtime dan `wiremock`/`httpmock` untuk test adapter HTTP.
Minimal empat test per adapter:

1. request body cocok dengan fixture (termasuk tool definitions),
2. respons teks diparse menjadi `ResponseBlock::Text`,
3. respons tool use diparse menjadi `ToolCall` dengan argumen JSON,
4. error 401/429/500 dipetakan ke varian yang benar.

Jangan memakai kredensial nyata di CI. Live test harus di-gate oleh environment variable dan
di-skip secara default.

## 6. Streaming

`stream` mengembalikan `CompletionStream` (pin box stream). Kontrak:

- event pertama `Started`,
- delta teks berurutan,
- tool call dirakit dari delta dan dikirim sebagai `ToolCallDelta`,
- `Completed` membawa `finish_reason` dan `usage` bila tersedia,
- error di tengah stream menjadi `StreamEvent::Error` dan stream berhenti.

Adapter yang belum mendukung streaming boleh mengembalikan
`ProviderError::NotImplemented`; CLI harus menampilkan fallback non-streaming, bukan menggantung.

## 7. Keamanan

- TLS wajib untuk provider cloud. Jangan menonaktifkan verifikasi sertifikat.
- Timeout koneksi dan total request harus eksplisit.
- Retry hanya untuk error transien, dengan backoff dan batas percobaan.
- Jangan mengikuti redirect ke host lain tanpa validasi.
- API key tidak boleh masuk ke URL query.
- `Debug` hanya melaporkan `api_key_present: bool`.
- Prompt dan respons adalah data sensitif: jangan log penuh kecuali debug eksplisit dengan
  peringatan.

## 8. Status saat ini

| Adapter | Status |
| --- | --- |
| `MockProvider` | Implemented (test/smoke; tool calls didukung) |
| `ScaffoldProvider` | Implemented (fail-closed untuk kind tanpa adapter khusus) |
| Anthropic Messages API | Implemented (teks + tool_use + `list_models`) |
| OpenAI Chat Completions | Implemented (teks + tools + `list_models`) |
| OpenAI-compatible (Ollama/vLLM/custom) | Implemented (teks + tools + `list_models`) |
| Gemini | Implemented (via permukaan OpenAI-compatible + `list_models`) |
| Streaming SSE | Scaffolded (`stream` mengembalikan `NotImplemented`) |

CLI memakai adapter nyata per kind; setiap panggilan `complete`/`stream`/
`list_models` yang belum didukung mengembalikan `ProviderError::NotImplemented` dengan pesan
yang menjelaskan apa yang kurang.
