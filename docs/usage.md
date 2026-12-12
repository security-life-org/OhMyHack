# Cara menggunakan OhMyHack

## Pilih mode berdasarkan data yang boleh keluar

| Tujuan | Perintah | Dampak |
| --- | --- | --- |
| Mencari nama file | `ohmyhack search auth` | Mencari path lokal, bukan isi file |
| Melihat prompt | `ohmyhack run --live --preview --file README.md "Ringkas dokumen"` | Membaca lampiran dan mencetak preview lokal |
| Mengirim satu pertanyaan | `ohmyhack run --live --confirm --file README.md "Ringkas dokumen"` | Meminta `yes` di terminal sebelum mengirim snapshot; tidak menjalankan tool |
| Memeriksa katalog dan scope lokal | `ohmyhack tools list`, `ohmyhack engagement list` | Tidak menguji target |
| Meminta agent meninjau repo | `ohmyhack run "Jelaskan struktur proyek"` | Mengirim context workspace; hasil tool dapat ikut terkirim pada iterasi berikutnya |

Perintah menggunakan direktori aktif sebagai workspace. Dari lokasi lain, gunakan `ohmyhack --workspace /path/ke/proyek search auth`. Path `--file` relatif terhadap workspace itu.

## Mengaktifkan completion dengan sengaja

1. Jalankan `ohmyhack init` sekali, lalu `ohmyhack config path`. Jika config sudah ada, edit file tersebut; tidak perlu menimpanya.
2. Pilih provider, endpoint, dan model yang tersedia di akun atau server Anda. Lihat [contoh konfigurasi](../examples/providers/README.md). Untuk provider berautentikasi, config hanya memuat **nama** environment variable; isi nilainya melalui pengelola secret atau shell lokal.
3. Untuk mengizinkan request, ubah `allow_provider_requests = true` pada bagian `[security]` yang sudah ada. Izin ini juga berlaku untuk provider loopback. `allow_network` adalah policy tool yang berbeda.
4. Jalankan `ohmyhack config validate`. Coba preview, lalu ganti `--preview` dengan `--confirm` jika payload dan tujuan sudah sesuai. Untuk memilih endpoint lokal yang sudah berisi model, tambahkan `--provider ollama` pada kedua perintah.

Jika preview ditolak karena ukuran, pilih file yang lebih kecil (maksimum 8 lampiran, masing-masing 8 KiB). Jika muncul `provider requests are disabled`, preview masih bisa dipakai. Jika provider menolak model atau kredensial, periksa ID model serta environment variable di shell yang meluncurkan CLI. Jangan tempel API key ke prompt atau laporan issue.

## Data yang tersimpan

Session agent dapat mencatat prompt, jawaban, argumen, dan hasil tool. `run --live --history PATH` juga dapat menyimpan percakapan teks lokal. Perlakukan keduanya sebagai data workspace sensitif. Untuk meninjau kemampuan yang benar-benar terhubung di CLI/TUI, lihat [status integrasi](status.md).
