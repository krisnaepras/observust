# TODO

Sumber status pekerjaan tunggal. Perbarui setiap kali pekerjaan dimulai, diblokir, atau selesai.
Terakhir diperbarui: **2026-12-01**

Legenda: `[ ]` belum · `[x]` selesai. Pekerjaan yang sedang berjalan dicatat di **Sedang dikerjakan**.

## Sedang dikerjakan

Belum ada. Pekerjaan berikutnya: **M0 · fondasi proyek**.

## M0 · Fondasi

- [x] Dokumentasi perencanaan v1.1 dan indeks [docs](README.md).
- [x] [ADR](decisions/README.md) 0001–0004, templat, dan aturan penggantian.
- [x] Repositori git dengan `.gitignore`, `.gitattributes`, dan `.editorconfig`.
- [ ] Package Cargo tunggal, `rust-toolchain.toml`, dan `Cargo.lock`.
- [ ] Profil rilis dengan LTO dan strip; catat ukuran binary awal.
- [ ] Konfigurasi TOML tervalidasi dan katalog sumber ([SPEC §2](spec/SPEC.md#2-identitas-konfigurasi-dan-akses)).
- [ ] `monitoring-rust doctor` baca-saja dengan redaksi rahasia ([SPEC §2](spec/SPEC.md#cara-mendaftarkan-project)).

## M1 · Host live

- [ ] Axum menyajikan API, SSE, dan aset UI yang tertanam saat build.
- [ ] Kolektor host per detik dengan buffer live 300 sampel dan grafik pembuka.
- [ ] Snapshot dan `metric_sample` melalui SSE; UI pulih setelah koneksi putus.
- [ ] Uji refresh, reconnect, dan graceful shutdown.

## M2 · Health check dan histori

- [ ] Probe HTTP dari konfigurasi dengan timeout, redirect, dan batas paralel.
- [ ] Fungsi transisi status di domain: dua gagal menjadi **Down**, satu sukses menjadi **Up**, sisanya **Unknown**.
- [ ] SQLite WAL, migrasi `user_version`, bucket 30 detik, dan retensi 7 hari.
- [ ] Status serta histori bertahan setelah restart; uji upgrade dari skema sebelumnya.

## M3 · Log dan event proses

- [ ] Adapter journald: pencarian, Live Tail, dan cursor.
- [ ] Adapter Docker Engine: selector nama container serta pasangan Compose, termasuk driver `journald`.
- [ ] Lifecycle systemd lewat zbus dan event Docker; status proses terpisah dari hasil HTTP.
- [ ] Halaman Logs: filter, paginasi cursor, hasil parsial, jeda, dan alur **Lihat log**.
- [ ] Uji reconnect, redeploy Compose, batas pesan 16 KiB, dan pelepasan upstream saat tanpa pelanggan.

## M4 · Uji rilis Linux

- [ ] Jalankan alur operator di VPS target pada desktop, mobile, dan keyboard.
- [ ] Buktikan p95 ≤ 1 detik dan seluruh anggaran [SPEC §9](spec/SPEC.md#9-anggaran-lightweight-dan-performa): RSS idle dan 5 tab, CPU, startup, binary, bundle UI, serta disk.
- [ ] Verifikasi isolasi scope, hasil parsial, retensi, dan konkurensi 1–5 tab.
- [ ] Sertakan contoh TOML, unit systemd, dan panduan instalasi.
- [ ] Tahap standalone selesai bila semua kriteria di [SPEC §8](spec/SPEC.md#8-kriteria-penerimaan-versi-pertama) terbukti.

## Tahap 2 · Errors

- [ ] `POST /api/v1/error-events` dengan token per service, HTTPS, dan deduplikasi `event_id`.
- [ ] Fingerprint dan pengelompokan issue; simpan stack trace, rilis, dan `trace_id` bila dikirim.
- [ ] Halaman Errors dengan tautan **Lihat log terkait**.
- [ ] Korelasi `traceparent` antar service.

## Tahap 3 · Hub dan agent

- [ ] Mode `standalone`, `hub`, dan `agent` dalam satu binary.
- [ ] Stream agent terautentikasi serta batch histori dengan retry dan buffer berbatas.
- [ ] UI pusat multi-host; sumber live yang terputus tetap ditandai jelas.

## Backlog

- [ ] Notifikasi.
- [ ] Statistik resource per container.
- [ ] Kompatibilitas protokol ingest pihak ketiga.
- [ ] Prototipe Leptos CSR sebagai pembanding UI ([DESIGN §5](design/DESIGN.md#5-stack-dan-rujukan-implementasi)).

## Keputusan terbuka

- Angka di [SPEC §9](spec/SPEC.md#9-anggaran-lightweight-dan-performa) adalah target awal; kunci atau sesuaikan setelah pengukuran M4.
- Interval 1 detik untuk target kritis hanya dipakai setelah uji beban.
- Versi SQLite minimum 3.51.3 atau backport resmi perlu dipastikan saat dependensi dikunci.
- Lisensi proyek belum dipilih; tetapkan sebelum repositori dipublikasikan.
- Remote git dan CI belum ada; tambahkan saat hosting dan alur rilis ditentukan.
