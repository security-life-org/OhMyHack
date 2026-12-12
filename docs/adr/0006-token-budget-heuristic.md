# ADR 0006 — Documented `bytes / 4` token estimate with exact accounting

**Status:** Accepted

## Context

Context budget membutuhkan estimasi token sebelum provider dipanggil. Tokenizer resmi berbeda per
model, menambah dependensi besar, dan berubah seiring model baru. Di sisi lain, melebihi context
window menyebabkan error provider yang mahal.

## Decision

- Estimasi biaya memakai `bytes / 4` (dibulatkan ke atas) untuk teks UTF-8.
- `ContextBudget` menyimpan `used`, `limit`, dan dapat melakukan akuntansi tepat melalui
  `try_consume(n)` ketika tokenizer tersedia.
- Setiap section memiliki prioritas (critical/high/normal/low); section critical tidak dipotong.
- Pemotongan dilaporkan (`dropped_messages`, `truncated`) dan tidak disembunyikan.
- Budget default 64k token dengan margin; batas minimum 1024.

## Consequences

**Positif**

- Tidak ada dependensi tokenizer; build cepat.
- Cukup konservatif untuk teks Latin dan kode.
- Mudah diganti dengan tokenizer nyata per provider tanpa mengubah API assembler.

**Negatif**

- Estimasi meleset untuk bahasa non-Latin (CJK, emoji) dan teks yang tokenize-nya tidak 4 byte/token.
- Bisa memotong terlalu agresif atau terlalu longgar.
- Tidak ada jaminan model tidak menolak karena context terlalu panjang.

## Mitigasi

- Margin budget dan pelaporan truncation.
- Tokenizer nyata direncanakan di backlog (Phase 1/2) dan dapat diaktifkan per provider.
- Test memastikan budget tidak pernah terlampaui menurut estimasi.

## Alternatives

- Tokenizer `tiktoken`-style: akurat untuk beberapa model, tetapi berat dan vendor-specific.
- Tanpa budget: berisiko error dan biaya tak terduga.
