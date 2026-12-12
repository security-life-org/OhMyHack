# OhMyHack

Bahasa Indonesia · [English](README.en.md)

![OhMyHack — terminal untuk code review berbasis Rust dengan policy dan approval](img/banner.png)

OhMyHack membantu operator meninjau source code dari terminal. Anda bisa mencari file secara lokal, meninjau persis apa yang akan dikirim ke model, atau menjalankan agent yang dapat meminta akses tool. **Untuk review satu file, mulai dengan preview:** mode ini tidak memerlukan API key dan tidak menghubungi provider.

## Instalasi dari source

Siapkan Git, Rust stable dan linker C. Linux adalah platform utama. Dari terminal:

```bash
git clone https://github.com/security-life-org/OhMyHack
cd OhMyHack
cargo install --locked --path crates/ohmyhack-cli
ohmyhack --version
```

Untuk menyimpan session agent antarproses, tambahkan `--features sqlite` pada perintah instalasi. Tanpa fitur itu, session store berada di memori. Lihat [panduan instalasi](docs/install.md) untuk build lokal, pembaruan, dan uninstall.

## Review pertama

Dari root checkout, jalankan:

```bash
ohmyhack init
ohmyhack doctor
ohmyhack search README
ohmyhack run --live --preview --file README.md "Ringkas petunjuk instalasi dan sebutkan prasyaratnya."
```

Hasil terakhir menampilkan provider, model, dan prompt yang memuat lampiran. **Tidak ada yang dikirim.** Untuk meninjau dan mengirim dalam satu proses, ikuti [panduan penggunaan](docs/usage.md). `run` tanpa `--live` berbeda: ia menjalankan agent loop dan dapat mengeksekusi tool. Jalankan hanya pada workspace tepercaya; proses anak berjalan dengan hak pengguna Anda.

## Dokumentasi

| Kebutuhan | Panduan |
| --- | --- |
| Instal, verifikasi, atau hapus binary | [Instalasi](docs/install.md) |
| Pilih mode, atur provider, dan tinjau lampiran | [Cara menggunakan](docs/usage.md) · [Konfigurasi](docs/configuration.md) · [Contoh provider](examples/providers/README.md) |
| Cari perintah atau flag | [Referensi CLI](docs/cli-reference.md) · `ohmyhack --help` |
| Cek fitur alpha dan batas integrasi | [Status](docs/status.md) · [Roadmap](docs/plan.md) · [Changelog](CHANGELOG.md) |
| Pahami risiko atau laporkan kerentanan | [Model ancaman](docs/security.md) · [Security policy](SECURITY.md) |
| Berkontribusi | [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Pengujian](docs/testing.md) |
| Pelajari implementasi | [Indeks dokumentasi dan ADR](docs/README.md) |

[Repositori resmi](https://github.com/security-life-org/OhMyHack) · [Lisensi Apache-2.0](LICENSE) · [Atribusi](NOTICE)
