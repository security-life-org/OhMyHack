# Security policy

## Status

OhMyHack berada pada tahap alpha. `run` dapat menjalankan tool dan kode proyek; proses tersebut memakai hak pengguna lokal. Gunakan workspace tepercaya. Untuk meninjau satu lampiran tanpa menjalankan tool, gunakan [mode preview](docs/usage.md).

## Melaporkan kerentanan

**Jangan buka issue publik.**

Kirim laporan ke `sudo3rs@security-life.org` dengan subjek `[ohmyhack security]`. Sertakan:

- versi/commit,
- deskripsi dampak,
- langkah reproduksi minimal,
- konfigurasi dan OS,
- apakah isu dapat dieksploitasi tanpa interaksi pengguna.

Kami akan mengonfirmasi penerimaan dalam beberapa hari kerja. Mohon beri waktu perbaikan sebelum
publikasi.

## Cakupan

Yang dianggap kerentanan:

- escape dari workspace melalui path/ symlink yang tidak terdeteksi,
- eksekusi proses tanpa approval atau tanpa batas yang diklaim,
- kebocoran API key ke config, log, session, audit, atau output CLI,
- bypass policy (`auto_approve` yang mengizinkan credential path/escape),
- tool yang mengklaim sukses padahal tidak melakukan apa pun,
- injeksi argumen yang melewati validasi schema/executor.

Di luar cakupan:

- isolasi kernel (belum ada),
- serangan dengan akses lokal sebagai user yang sama dan sudah memiliki izin menulis file config
  atau binary.

## Jaminan saat ini

- Policy memeriksa path yang diajukan kepadanya; ini bukan pemindai secret dalam isi file. Output tool dan riwayat sesi dapat memuat data sensitif.
- Approval membatasi keputusan harness, bukan akses filesystem atau jaringan proses anak. Jangan anggap `allow_network = false` sebagai firewall OS.
- Config tidak menyimpan secret; hanya nama environment variable.
- Fitur yang belum ada mengembalikan error `NotImplemented`.

Lihat [docs/security.md](docs/security.md) untuk model ancaman lengkap dan risiko residual.

## Versi yang didukung

Hanya versi terbaru di branch utama. Belum ada backport untuk versi lama.
