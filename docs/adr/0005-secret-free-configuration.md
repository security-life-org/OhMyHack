# ADR 0005 — Configuration references secrets by environment variable

**Status:** Accepted

## Context

Menyimpan API key di file config adalah kebiasaan umum, tetapi menghasilkan risiko: file ter-commit,
backup, atau terbaca proses lain. Menyimpan key di keyring menambah dependensi platform dan
kompleksitas.

## Decision

- Config hanya menyimpan **nama** environment variable (`api_key_env`), bukan nilainya.
- Nilai dibaca saat runtime dari environment.
- `doctor`, `provider list`, `provider show`, dan error hanya melaporkan present/missing.
- `Debug` untuk provider hanya memuat `api_key_present: bool`.
- File config ditulis dengan permission `0600` di Unix.
- Template `init` menjelaskan cara export key.

## Consequences

**Positif**

- Config aman untuk di-share dan di-commit (kecuali path).
- Tidak ada secret di session store atau audit.
- Sederhana dan portable.

**Negatif**

- Pengguna harus mengelola environment sendiri.
- Proses anak hanya menerima key jika ada di allowlist (saat ini tidak).
- Belum ada integrasi keyring; dapat ditambahkan sebagai fitur opsional tanpa mengubah config.

## Alternatives

- Plaintext di config: ditolak.
- Keyring: lebih aman untuk desktop, tetapi menambah dependensi dan belum diperlukan di Phase 0.
- File `.env` otomatis: berisiko dan ambigu; pengguna dapat mengelola sendiri.
