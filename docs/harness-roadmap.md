# Unified harness roadmap

Ambil pola UX, bukan menjalankan harness lain sebagai subprocess. Asumsi: OMP berarti Oh My Pi. Inspirasi tidak berarti kompatibilitas konfigurasi atau akun.

| Inspirasi | Yang diadopsi di ohmyhack | Status |
| --- | --- | --- |
| OMP / Pi | Runtime modular dan extension deklaratif yang dipilih operator | Planned |
| Codex | Review diff dan approval eksplisit sebelum tindakan | Konfirmasi snapshot prompt tersedia di CLI; diff belum |
| [OpenCode](https://opencode.ai/docs/cli) | Picker provider/model dan CLI noninteraktif dengan JSON | Picker lokal dan `run --live` tersedia |
| Claude Code | Instruksi proyek, skill, dan kelanjutan sesi | Planned untuk chat live |
| Aider | Peta repo ringkas dan diff yang mudah ditinjau | Pencarian path lokal tersedia; peta simbol dan diff belum |

## Urutan implementasi

1. **Context dan approval:** pemilihan file lokal → preview prompt dan provider/model → persetujuan snapshot. CLI `--confirm` membaca file sekali dan menampilkan endpoint yang dipakai adapter. Test terminal memverifikasi penolakan, EOF, dan persetujuan atas snapshot yang tidak berubah. TUI menyusul.
2. **Review dan pelaporan:** temuan dengan `file:baris`, bukti, keyakinan, dan remediasi; operator meninjau sebelum ekspor Markdown/JSON. File dan respons provider diperlakukan sebagai data, bukan izin.
3. **Sesi dan navigasi:** streaming, resume opt-in, pencarian simbol lokal, dan batas konteks yang terlihat. Jangan otomatis membawa riwayat ke provider lain.
4. **Ekstensi:** mulai dari skill dan template deklaratif, tanpa subprocess otomatis. Pisahkan izin provider, file, dan eksekusi. Utamakan review defensif dan remediasi yang diawasi operator.

Exit criteria beta: fixture end-to-end membuktikan penolakan tidak membuka koneksi, payload yang disetujui tidak dibaca ulang, dan laporan hanya memuat temuan yang dipilih operator.
