# Status fitur: alpha

| Area | Yang tersedia | Batas saat digunakan |
| --- | --- | --- |
| Review lokal | Pencarian path, preview lampiran, review dan export laporan lokal | Preview tidak membuat request; kebenaran temuan tetap perlu ditinjau manusia |
| Completion | Adapter Anthropic Messages dan OpenAI-compatible, termasuk endpoint Gemini, Ollama, dan vLLM | Respons non-streaming; dukungan model bergantung pada server |
| Agent | Iterasi model/tool, policy, session dan audit | Approval proses bukan isolasi OS; tool test menjalankan kode proyek |
| Tool | 14 definisi dengan implementasi terdaftar | Registrasi tidak menjamin setiap tool tersedia pada setiap run. `mcp_call` memerlukan router yang disediakan host |
| Engagement | Registry lokal, acceptance, approval, pencabutan dan verifikasi ledger | `engagement check` mengevaluasi keputusan saja. Record scope bukan sandbox atau izin jaringan global |
| Chat | Antarmuka terminal interaktif | Integrasi approval dan ketersediaan slash command berbeda antar-entry point; gunakan CLI untuk review dan konfirmasi snapshot |
| Pencarian simbol | Pencocokan berbasis pola | Tidak melakukan resolusi simbol lintas bahasa seperti compiler |
| Penyimpanan | In-memory; SQLite melalui fitur build | Riwayat dan hasil tool dapat memuat data sensitif |

Untuk memeriksa build sendiri: `ohmyhack --version`, `ohmyhack doctor`, dan `ohmyhack tools list`. Untuk verifikasi source, lihat [pengujian](testing.md). Streaming SSE, parser Tree-sitter, dan sandbox kernel tidak tersedia pada snapshot ini. [Roadmap](plan.md) membedakan pekerjaan berikutnya dari fitur yang sudah bisa dipakai.
