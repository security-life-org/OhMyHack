# ADR 0002 — Policy is a separate deterministic engine

**Status:** Accepted

## Context

Model dapat menghasilkan tool call apa pun, termasuk yang berbahaya. Jika setiap tool
mengimplementasikan pengecekan izinnya sendiri, akan ada banyak jalur dan mudah lupa. Jika policy
bergantung pada model atau heuristik, keputusan tidak dapat diaudit.

## Decision

`ohmyhack-policy` adalah engine murni:

```text
evaluate(SecurityConfig, PolicyAction, filesystem metadata) -> PolicyDecision
```

- Tidak ada I/O selain metadata filesystem untuk containment.
- Tidak ada async, tidak ada panggilan model.
- Urutan evaluasi tetap: validasi target → sensitive path → normalisasi/containment → mode →
  matriks kategori → approval.
- Tool tidak pernah memanggil policy; agent mengevaluasi sebelum eksekusi.
- `ToolRegistry` tidak membaca `PermissionKind` untuk otorisasi.

## Consequences

**Positif**

- Keputusan dapat diuji sebagai fungsi murni.
- Satu tempat untuk audit dan perubahan kebijakan.
- Tool tidak dapat menjadi bypass.

**Negatif**

- Agent harus memetakan setiap `ToolCall` ke `PolicyAction` dengan benar.
- Policy tidak mengetahui detail semantik tool; ia bekerja pada kategori dan path.
- Perubahan matrix memengaruhi UX secara global.

## Alternatives

- Policy di dalam setiap tool: fleksibel, tetapi tidak konsisten dan sulit diaudit.
- Policy di provider adapter: salah tempat; adapter tidak boleh memutuskan eksekusi.
