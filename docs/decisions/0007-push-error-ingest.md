# 0007 · Error ingest push dan notifikasi

- Status: Diterima
- Tanggal: 2026-12-02
- Cakupan: v0.2.0
- Rujukan: [errors.md](../errors.md) · [SPEC §5](../spec/SPEC.md#5-kontrak-api-dan-stream-v1)

## Konteks

Log lokal saja tidak cukup ketika backend berada di VPS lain, dan dashboard pasif tidak memberi tahu operator saat error muncul. Error tracking membutuhkan jalur push dari aplikasi, identitas service yang tidak dapat dipalsukan, deduplikasi, serta notifikasi.

## Keputusan

- Aplikasi mengirim `POST /api/v1/error-events` dengan token per service.
- Token disimpan sebagai hash SHA-256 di SQLite dan hanya ditampilkan sekali saat dibuat.
- Error dikelompokkan menjadi issue dengan fingerprint stabil; event duplikat `event_id` tidak menambah hitungan.
- Issue disimpan di SQLite, ditampilkan di halaman **Errors**, dan dapat ditandai selesai.
- Notifikasi dikirim ke webhook generik dan Telegram untuk issue baru, regresi, service Down, dan pemulihan.
- Kontrak HTTP menjadi integrasi utama; SDK bahasa ditunda.

## Konsekuensi

- Hub harus dapat dijangkau backend melalui HTTPS atau jaringan privat.
- Dashboard belum memiliki autentikasi aplikasi; akses harus dilindungi VPN/reverse proxy.
- Error event dibatasi 64 KiB dan 120 permintaan per menit per token.
- Log remote tetap membutuhkan agent/forwarder terpisah; detail error membawa stack trace dan context agar tetap berguna tanpa log host.
- Fingerprint dan aturan retensi harus dievaluasi dari data nyata agar grouping tidak terlalu kasar atau terlalu pecah.
