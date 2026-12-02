# TODO

Sumber status pekerjaan tunggal. Perbarui setiap kali pekerjaan dimulai, diblokir, atau selesai.
Terakhir diperbarui: **2026-12-02**

Legenda: `[ ]` belum · `[x]` selesai. Pekerjaan yang sedang berjalan dicatat di **Sedang dikerjakan**.

## Sedang dikerjakan

- [ ] Verifikasi lapangan adapter Docker dan systemd pada host Linux dengan daemon aktif.
- [ ] Uji `docker compose up` dengan mount journald/D-Bus dan installer systemd di VM Linux bersih.

## M0 · Fondasi

- [x] Dokumentasi perencanaan v1.1 dan indeks [docs](README.md).
- [x] [ADR](decisions/README.md) 0001–0004, templat, dan aturan penggantian.
- [x] Repositori git dengan `.gitignore`, `.gitattributes`, dan `.editorconfig`.
- [x] Package Cargo tunggal, `rust-toolchain.toml` 1.100.1, dan `Cargo.lock`.
- [x] Profil rilis LTO + strip; binary 15 MB.
- [x] Konfigurasi TOML tervalidasi dan katalog sumber ([SPEC §2](spec/SPEC.md#2-identitas-konfigurasi-dan-akses)).
- [x] `observust doctor` baca-saja dengan redaksi rahasia ([SPEC §2](spec/SPEC.md#cara-mendaftarkan-project)).
- [x] SQLite bundled 3.54.1, WAL, migrasi `user_version`.

## M1 · Host live

- [x] Axum menyajikan API, SSE, dan aset UI yang tertanam saat build.
- [x] Kolektor host per detik dengan buffer live 300 sampel dan grafik pembuka.
- [x] Snapshot dan `metric_sample` melalui SSE; UI memuat ulang snapshot saat tersambung.
- [x] Uji refresh, reconnect EventSource, dan graceful shutdown (SIGTERM, drain antrean, checkpoint SQLite).

## M2 · Health check dan histori

- [x] Probe HTTP dari konfigurasi dengan timeout, redirect `none`, dan batas 8 probe paralel.
- [x] Fungsi transisi status di domain: dua gagal menjadi **Down**, satu sukses menjadi **Up**, sisanya **Unknown**.
- [x] SQLite WAL, migrasi, bucket 30 detik, retensi 7 hari, dan checkpoint saat shutdown.
- [x] Status serta histori bertahan setelah restart; pemulihan status dari histori.
- [ ] Uji upgrade dari skema lama ketika migrasi kedua tersedia.

## M3 · Log dan event proses

- [x] Adapter journald: pencarian, Live Tail, cursor, dan parsing fixture.
- [x] Adapter Docker Engine: selector nama container serta pasangan Compose, termasuk pemetaan driver journald.
- [x] Lifecycle systemd lewat zbus dan event Docker; status proses terpisah dari hasil HTTP.
- [x] Halaman Logs: filter, paginasi cursor, hasil parsial, jeda, dan alur **Lihat log**.
- [x] Batas pesan 16 KiB dengan penanda dipotong.
- [ ] Uji host nyata: reconnect journald/Docker, redeploy Compose, dan pelepasan upstream saat pelanggan terakhir keluar.

## M4 · Uji rilis Linux

- [x] Jalankan alur operator langsung di WSL2: Ringkasan, Layanan, Logs, pencarian, paginasi, Live Tail, dan render desktop.
- [ ] Jalankan alur operator di VPS target pada desktop, mobile, dan keyboard.
- [x] Ukur anggaran lokal: binary 15 MB, RSS 14,6 MiB idle, CPU 0,1–0,3%, startup 70 ms, bundle 125 KB gzip.
- [ ] Buktikan p95 ≤ 1 detik, RSS beban penuh, dan pertumbuhan disk 7 hari di VPS target.
- [x] Verifikasi isolasi scope, retensi unit, dan 5 koneksi SSE bersamaan.
- [ ] Uji hasil parsial melalui batas 10.000 baris/5 detik pada sumber nyata.
- [x] Sertakan contoh TOML, unit systemd, dan panduan instalasi.
- [ ] Tahap standalone selesai bila semua kriteria di [SPEC §8](spec/SPEC.md#8-kriteria-penerimaan-versi-pertama) terbukti.

## Verifikasi lapangan

- [ ] journald asli dengan ribuan entri dan rotasi.
- [ ] Docker daemon: log, event lifecycle, container Compose, dan redeploy.
- [ ] systemd asli: start, stop, restart, dan reconnect D-Bus.
- [ ] VPS target: beban 20 layanan/100 log per detik, 5 tab, latensi, dan disk 7 hari.

## M5 · Distribusi

- [x] `install.sh` dengan checksum SHA256, user, unit systemd, config awal, rollback binary, upgrade, dan uninstall/purge.
- [x] Dukungan `--no-systemd`, `--archive`, `--version`, `--prefix`, dan `--dry-run`.
- [x] Workflow rilis `x86_64`/`aarch64`, tarball, checksum, installer yang dirender, dan GitHub Release.
- [x] CI fmt/clippy/test, lint/typecheck frontend, shellcheck, dan `bash -n`.
- [x] [docs/install.md](install.md) dan [ADR 0005](decisions/0005-installer-systemd.md).
- [x] Dockerfile multi-arch `amd64`/`arm64`, image GHCR, healthcheck, `compose.yaml`, dan config Docker.
- [x] [ADR 0006](decisions/0006-docker-multiarch.md) untuk batas dan keamanan kanal Docker.
- [x] Publikasikan repo dan tag [`v0.2.0`](https://github.com/krisnaepras/observust/releases/tag/v0.2.0); aset native, checksum, installer, dan manifest GHCR sudah diverifikasi.
- [x] Verifikasi manifest GHCR publik `amd64`/`arm64` dan image berjalan lokal.
- [ ] Uji `docker compose up` dengan mount journald/D-Bus pada host systemd.
- [ ] Uji installer dengan systemd asli di Ubuntu 22.04/24.04, Debian 12, dan Rocky 9.
- [ ] Tambahkan paket `.deb`/`.rpm`, signature artefak, dan SBOM.

## M6 · Error tracking

- [x] `POST /api/v1/error-events` dengan token per service, deduplikasi `event_id`, dan validasi payload.
- [x] Tabel `error_events`, `issues`, dan `service_tokens`, fingerprint grouping, resolusi, dan regresi.
- [x] CLI `observust token create|list|revoke`.
- [x] Halaman Errors dengan stack trace, context, breadcrumbs, release, trace/request ID, dan tautan log lokal.
- [x] Alert webhook dan Telegram untuk issue baru, regresi, service Down, dan pemulihan.
- [x] [ROADMAP errors](errors.md), [ADR 0007](decisions/0007-push-error-ingest.md), dan contoh integrasi curl/Node/Python.
- [ ] Uji Telegram/email pada deployment nyata dan tambahkan cooldown alert yang dapat dikonfigurasi.
- [ ] SDK bahasa dan korelasi trace otomatis.
- [ ] Log remote/agent multi-host.

## Tahap 2 · Errors

- [x] `POST /api/v1/error-events` dengan token per service, HTTPS, dan deduplikasi `event_id`.
- [x] Fingerprint dan pengelompokan issue; simpan stack trace, rilis, dan `trace_id` bila dikirim.
- [x] Halaman Errors dengan tautan **Lihat log terkait** untuk service lokal.
- [ ] Korelasi `traceparent` otomatis antar service.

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

- Angka di [SPEC §9](spec/SPEC.md#9-anggaran-lightweight-dan-performa) adalah target awal; kunci atau sesuaikan setelah pengukuran VPS target.
- Interval 1 detik untuk target kritis hanya dipakai setelah uji beban.
- Remote git dan URL installer publik belum ditentukan.
- Signature artefak dan paket `.deb`/`.rpm` ditunda sampai kanal rilis stabil.
