# ADR 0004 — In-memory store by default, SQLite behind a feature

**Status:** Accepted

## Context

Session persistence dibutuhkan untuk resume, audit, dan debugging. SQLite menambah dependensi besar
(`sqlx`, runtime async, build time). Banyak penggunaan awal (test, smoke run, CI) tidak membutuhkan
persistensi.

## Decision

- `SessionStore` adalah trait async.
- `InMemoryStore` selalu tersedia dan menjadi default build.
- `SqliteSessionStore` berada di balik feature `sqlite` pada `ohmyhack-session`.
- `ohmyhack-cli` meneruskan feature `sqlite` (default off).
- Tanpa feature tersebut, perintah session memakai store kosong dan **memberi tahu pengguna** bahwa
  session tidak persisten.
- Kedua backend memiliki invariant yang sama dan diuji terpisah.

## Consequences

**Positif**

- Build default cepat dan dependensi minimal.
- Test tidak membutuhkan file database.
- Pengguna yang membutuhkan persistensi dapat mengaktifkan feature secara eksplisit.

**Negatif**

- Dua implementasi harus dijaga konsisten.
- Perilaku CLI berbeda tergantung feature; harus dijelaskan di output dan dokumentasi.
- CI harus menguji kedua konfigurasi.

## Alternatives

- SQLite selalu aktif: sederhana, tetapi menambah biaya build untuk semua pengguna.
- Hanya in-memory: tidak ada resume, audit hilang saat proses berhenti.
