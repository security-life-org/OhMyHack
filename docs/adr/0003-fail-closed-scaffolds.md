# ADR 0003 — Unimplemented features fail closed with explicit errors

**Status:** Accepted

## Context

Scaffold sering kali mengembalikan nilai dummy agar kompilasi atau UI terlihat berhasil. Untuk
harness yang menjalankan perintah dan menulis file, sukses palsu berbahaya: pengguna dapat mengira
perubahan sudah dilakukan.

## Decision

Setiap fitur yang belum diimplementasikan mengembalikan error bertipe dan exit code khusus:

- `ProviderError::NotImplemented`
- `ToolError::NotImplemented`
- `McpError::NotImplemented`
- `AgentError::NotImplemented`
- CLI exit code `5`

Tidak ada fallback diam-diam, tidak ada respons model palsu, tidak ada "success" untuk operasi yang
tidak terjadi. UI menampilkan status scaffold secara eksplisit.

## Consequences

**Positif**

- Perilaku jujur dan dapat diprediksi.
- Test dapat membedakan "belum ada" dari "gagal".
- Pengguna tidak mengambil keputusan berdasarkan hasil palsu.

**Negatif**

- Demo end-to-end belum bisa dilakukan sampai Phase 1.
- Beberapa perintah terlihat "belum berguna" meskipun plumbing-nya sudah nyata.
- Perlu disiplin agar scaffold tidak berubah menjadi implementasi setengah jadi tanpa test.

## Alternatives

- Dummy response: berbahaya dan menyesatkan.
- Menyembunyikan fitur yang belum ada: pengguna tidak tahu rencana dan status.
