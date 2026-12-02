# Architecture Decision Records

Catatan keputusan yang sulit dibalik dan memengaruhi lebih dari satu modul. Detail implementasi tetap di [DESIGN](../design/DESIGN.md); ADR menyimpan keputusan, status, dan konsekuensinya.

## Kapan menulis ADR

Tulis saat keputusan mengubah arsitektur, penyimpanan, protokol, atau alur operator dan biaya pembalikannya signifikan. Perubahan kecil, pemilihan library rutin, dan detail yang sudah dijelaskan DESIGN tidak perlu ADR.

## Aturan

- Satu keputusan per file: `NNNN-judul-singkat.md`, nomor berurutan dan tidak dipakai ulang.
- ADR yang sudah diterima tidak diedit isinya. Buat ADR baru dan tandai yang lama **Digantikan oleh ADR-NNNN**.
- Tautkan alasan lengkap ke SPEC atau DESIGN; jangan menyalin seluruh bagian.
- Perbarui tabel indeks saat menambah atau mengganti ADR.
- Perubahan ADR diikuti entri [CHANGELOG](../CHANGELOG.md) dan item [TODO](../TODO.md) bila masih dikerjakan.

## Indeks

| ADR | Keputusan | Status |
| --- | --- | --- |
| [0001](0001-standalone-satu-binary.md) | Standalone satu binary per VPS, hub dan agent menyusul | Diterima |
| [0002](0002-sse-untuk-realtime.md) | SSE untuk pembaruan realtime, REST untuk permintaan | Diterima |
| [0003](0003-sqlite-lokal-untuk-histori.md) | SQLite lokal untuk histori, log mentah tetap di sumber | Diterima |
| [0004](0004-log-langsung-dari-sumber.md) | Log dibaca langsung dari journald atau Docker Engine | Diterima |
| [0005](0005-installer-systemd.md) | Distribusi lewat installer systemd dan GitHub Releases | Diterima |
| [0006](0006-docker-multiarch.md) | Image Docker multi-arch sebagai kanal sekunder | Diterima |
| [0007](0007-push-error-ingest.md) | Error ingest push, token service, dan notifikasi | Diterima |

Templat: [0000-template.md](0000-template.md).
