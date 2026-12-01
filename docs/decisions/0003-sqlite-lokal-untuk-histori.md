# 0003 · SQLite lokal untuk histori

- Status: Diterima
- Tanggal: 2026-12-01
- Cakupan: penyimpanan v1
- Rujukan: [SPEC §3](../spec/SPEC.md#3-metrik-host-histori-dan-status) · [DESIGN · SQLite dan batas kapasitas](../design/DESIGN.md#sqlite-dan-batas-kapasitas)

## Konteks

Histori metrik, hasil health check, dan transisi status harus bertahan setelah restart tanpa menambah layanan database eksternal. Beban tulis berasal dari satu host dan volume awal kecil; jalur live tidak boleh menunggu transaksi.

## Keputusan

Gunakan SQLite lokal melalui `tokio-rusqlite` dengan fitur `bundled`, WAL, satu koneksi penulis, migrasi `user_version`, serta retensi 7 hari. Log mentah tidak disalin; sumber log tetap menjadi pemilik retensinya.

## Konsekuensi

- Backup memakai SQLite Backup API dan restore wajib diuji sebelum rilis.
- Antrean tulis berbatas; penulisan yang terlewat ditandai lewat `stream_state`, bukan memblokir data live.
- Kerusakan disk menghilangkan histori lokal; ini diterima untuk alat observasi satu host.
