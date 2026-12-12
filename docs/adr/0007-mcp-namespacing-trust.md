# ADR 0007 — MCP tools are namespaced external trust boundaries

**Status:** Accepted

## Context

MCP memungkinkan tool dari proses eksternal. Tanpa aturan, tool MCP dapat menimpa tool bawaan,
membingungkan model, atau menyamarkan asal aksi. Server MCP juga tidak berada di bawah kontrol
harness.

## Decision

- Setiap tool MCP diberi nama `mcp__<server>__<tool>`.
- Nama yang tidak sesuai pola atau server tidak terdaftar ditolak.
- Tool MCP memerlukan `PermissionKind::Mcp` dan tunduk pada policy yang sama.
- Hasil MCP diperlakukan sebagai data tidak tepercaya.
- Discovery gagal total bila satu server gagal (fail closed), bukan daftar parsial.
- Server tidak di-spawn otomatis; harus dikonfigurasi eksplisit.
- Transport (Phase 3) harus memakai program absolut, environment minimal, timeout, dan process
  group kill.

## Consequences

**Positif**

- Asal tool terlihat di UI, log, dan audit.
- Tidak ada tabrakan nama dengan builtin.
- Policy tetap satu pintu.

**Negatif**

- Nama tool lebih panjang dan kurang nyaman bagi model.
- Model perlu diberi tahu konvensi nama.
- Kegagalan satu server dapat menonaktifkan seluruh discovery.

## Alternatives

- Nama polos: rawan tabrakan dan menyamarkan asal.
- Prefix otomatis tanpa validasi: masih bisa collision dan sulit diaudit.
