# 0002 · SSE untuk pembaruan realtime, REST untuk permintaan

- Status: Diterima
- Tanggal: 2026-12-01
- Cakupan: kontrak API v1
- Rujukan: [SPEC §5](../spec/SPEC.md#5-kontrak-api-dan-stream-v1) · [DESIGN §1](../design/DESIGN.md#1-arsitektur)

## Konteks

Dashboard menerima sampel host, perubahan status, dan baris log dari server. Hampir semua aliran bersifat satu arah. Tindakan operator seperti membuka histori, mencari log, dan memuat ulang snapshot membutuhkan permintaan terpisah yang mudah diuji dan dibatasi.

## Keputusan

Gunakan satu koneksi SSE per tab untuk snapshot awal dan pembaruan, dengan `schema_version`, revisi, dan `stream_state`. REST menangani snapshot ulang, histori, pencarian, dan tindakan. WebSocket hanya dipertimbangkan bila muncul kebutuhan pertukaran dua arah pada satu koneksi.

## Konsekuensi

- Reconnect, keepalive, dan baseline snapshot harus diuji; setelah putus, snapshot terbaru menjadi titik mulai.
- Klien lambat ditangani dengan buffer berbatas dan penanda celah, bukan menahan seluruh event.
- Proxy harus menonaktifkan buffering untuk rute SSE.
