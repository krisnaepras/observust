# 0004 · Log dibaca langsung dari journald atau Docker Engine

- Status: Diterima
- Tanggal: 2026-12-01
- Cakupan: pencarian dan Live Tail
- Rujukan: [SPEC §4](../spec/SPEC.md#4-log-dan-investigasi) · [DESIGN · Adapter sumber](../design/DESIGN.md#adapter-sumber-dan-bagian-yang-digunakan-ulang)

## Konteks

Host sudah menyimpan log di journald atau Docker Engine. Menyalin seluruh log ke SQLite menggandakan penyimpanan, memperlambat ingest, dan membuat retensi berbeda dari sumber aslinya.

## Keputusan

Adapter journald dan Docker membaca sumber secara langsung untuk pencarian dan Live Tail. Katalog konfigurasi memetakan selector ke `source_id` yang stabil. Satu pembacaan upstream dibagikan untuk sumber aktif dan dilepas setelah pelanggan terakhir keluar.

## Konsekuensi

- Hasil bergantung pada retensi sumber; UI harus membedakan **Tidak ada hasil**, **Data di luar retensi**, dan **Sumber tidak tersedia**.
- Cursor dan kelengkapan hasil berbeda per adapter; hasil parsial harus diberi penanda.
- Live Tail tidak dapat membaca log yang sudah dihapus sumber, termasuk setelah redeploy.
