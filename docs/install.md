# Instalasi dan pemeliharaan

Gunakan Git, linker C, dan Rust stable melalui rustup. Manifest menyatakan Rust 1.88 sebagai minimum; gunakan stable terkini untuk dependency yang dikunci di `Cargo.lock`. Koneksi diperlukan untuk clone dan unduhan dependency pertama. API key tidak diperlukan untuk build.

```bash
git clone https://github.com/security-life-org/OhMyHack
cd OhMyHack
rustup update stable
cargo install --locked --path crates/ohmyhack-cli
ohmyhack --version
ohmyhack --help
```

`cargo install` memasang binary `ohmyhack` di direktori bin Cargo, biasanya `~/.cargo/bin` pada Linux. Jika shell melaporkan `command not found`, coba `~/.cargo/bin/ohmyhack --version` dan periksa `PATH`. Jika linker `cc` tidak ditemukan, pasang toolchain C dari distribusi Anda.

**Build tanpa instalasi:** dari root checkout gunakan `cargo run --locked -p ohmyhack-cli -- doctor`. Untuk penyimpanan session SQLite, gunakan `cargo install --locked --features sqlite --path crates/ohmyhack-cli`. Ini terpisah dari `--history` pada completion teks.

**Update:** simpan perubahan lokal, pilih revisi upstream yang ingin digunakan, lalu jalankan kembali perintah instalasi dengan pilihan fitur yang sama dan `--force`. **Uninstall:** `cargo uninstall ohmyhack-cli`. Ini menghapus binary Cargo, bukan workspace, config, database, atau riwayat. Untuk menemukan config, gunakan `ohmyhack config path` sebelum uninstall.

Berikutnya: [review pertama dan pilihan mode](usage.md).
