# Contributing to ohmyhack

Terima kasih. Proyek ini menekankan kejelasan batas keamanan dan kejujuran status fitur.

## Sebelum mulai

1. Baca [docs/design.md](docs/design.md), [docs/security.md](docs/security.md), dan
   [docs/structure.md](docs/structure.md).
2. Cek [docs/plan.md](docs/plan.md) untuk mengetahui apa yang sudah implemented dan apa yang masih
   scaffolded.
3. Baca [Code of Conduct](CODE_OF_CONDUCT.md), lalu cari [issue yang sudah ada](https://github.com/security-life-org/OhMyHack/issues). Untuk perubahan besar, diskusikan desain terlebih dahulu. Untuk laporan kerentanan gunakan kanal privat di [SECURITY.md](SECURITY.md).

## Lingkungan

- Rust stable ≥ 1.88 (edition 2024).
- Linux adalah target utama; Fedora referensi.
- Tool: `rustfmt`, `clippy`, `cargo-audit` (opsional), `cargo-deny` (opsional).

```bash
rustup component add rustfmt clippy
cargo build --workspace
cargo test --workspace
```

## Alur kerja

```bash
git switch -c feat/short-description
# edit + test
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p ohmyhack-session --features sqlite
cargo doc --workspace --no-deps
```

Commit message: ringkas, imperatif, jelaskan **mengapa**. Contoh:

```text
policy: deny symlinked paths on write

Symlink writes could escape containment after canonicalization. Reject any
symlink component in the resolved path and cover it with a regression test.
```

## Aturan kode

- Tidak ada `unsafe` (dilarang lint workspace).
- Tidak ada `unwrap()`/`expect()` pada input eksternal di jalur produksi.
- Error memakai tipe crate (`ToolError`, `ProviderError`, dst.), bukan `anyhow` di library.
- Jangan menambah dependensi tanpa alasan yang jelas; sebutkan di PR.
- Jangan menaruh secret, token, atau kredensial di kode, test, fixture, atau dokumentasi.
- Ikuti batas dependensi di [docs/structure.md](docs/structure.md). Jangan menambah edge yang
  menciptakan siklus.
- Tipe yang melewati batas crate harus `pub`, terdokumentasi, dan (bila dipersistenkan)
  `Serialize`/`Deserialize`.

## Menambah fitur

1. Tentukan phase dan exit criteria.
2. Jika belum lengkap, gunakan pola **fail closed**: kembalikan error `NotImplemented` yang jelas,
   jangan simulasi sukses.
3. Tambahkan test positif dan negatif, termasuk batas keamanan.
4. Perbarui dokumentasi status (`docs/plan.md`, `README.md`) dan ADR bila keputusan arsitektural
   berubah.
5. Pastikan `doctor`/CLI tidak mengklaim kemampuan yang belum ada.

## Test

- Test unit di `mod tests` pada file yang sama.
- Fixture filesystem memakai `tempfile`.
- Jangan memakai network atau kredensial nyata.
- Test keamanan wajib untuk perubahan pada policy, executor, atau tool.
- Integration test CLI berada di `crates/ohmyhack-cli/tests`; untuk skenario konfirmasi terminal lihat `tests/confirm_pty.py` dan [docs/testing.md](docs/testing.md).

## Dokumentasi

- Bahasa Indonesia untuk penjelasan, istilah teknis tetap Inggris.
- Gunakan status vocabulary: **Implemented**, **Scaffolded**, **Planned**.
- Jangan menulis klaim keamanan yang tidak ditegakkan kode.
- Perbarui [docs/README.md](docs/README.md) bila menambah dokumen.

## Review checklist

- [ ] Batas dependensi tetap acyclic.
- [ ] Tidak ada penurunan keamanan (containment, approval, secret handling).
- [ ] Fitur scaffold gagal eksplisit.
- [ ] Test baru mencakup jalur gagal.
- [ ] Format, clippy, dan test bersih.
- [ ] Dokumentasi dan status diperbarui.

## Pelaporan keamanan

Jangan buka issue publik. Ikuti [SECURITY.md](SECURITY.md).

## Lisensi

Dengan berkontribusi, Anda setuju bahwa kontribusi dilisensikan di bawah Apache-2.0.
