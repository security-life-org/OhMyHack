# ADR 0001 — Single Rust workspace with a strict dependency direction

**Status:** Accepted

## Context

Proyek perlu memisahkan domain, policy, eksekusi OS, tool, provider, dan UI tanpa membuat build
lambat atau siklus dependensi. Alternatifnya adalah banyak repository atau satu crate besar.

## Decision

Satu Cargo workspace dengan 12 crate dan aturan dependensi satu arah menuju `ohmyhack-core`:

- `core` tidak bergantung pada crate internal lain,
- lapisan domain (`provider`, `context`, `policy`, `executor`, `workspace`, `session`, `mcp`) hanya
  bergantung pada `core`,
- `tools` bergantung pada `core`, `executor`, `workspace` (bukan `policy`),
- `agent` adalah integrator,
- `cli` adalah composition root.

Edition 2024, resolver 3, `unsafe_code = "forbid"` di seluruh workspace.

## Consequences

**Positif**

- Batas keamanan terlihat di `Cargo.toml`: tool tidak dapat mengimpor policy secara langsung.
- Build paralel dan incremental.
- Test per lapisan cepat dan terisolasi.

**Negatif**

- Perubahan tipe lintas crate memerlukan koordinasi.
- Beberapa trait harus diletakkan di `core` untuk menghindari siklus.
- Menambah crate memerlukan update metadata dan dokumentasi.

## Alternatives

- Satu crate dengan modul: build lebih sederhana, tetapi batas keamanan hanya konvensi.
- Multi-repository: isolasi kuat, tetapi versi dan CI jauh lebih mahal untuk proyek satu orang.
