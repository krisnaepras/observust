# Changelog

Perubahan penting untuk operator dan kontributor. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan versi mengikuti [SemVer](https://semver.org/lang/id/). Rilis `0.x` menandai implementasi standalone; `1.0.0` ditetapkan setelah seluruh kriteria [SPEC §8](spec/SPEC.md#8-kriteria-penerimaan-versi-pertama) terbukti.

## [Unreleased]

Belum ada perubahan setelah `0.2.0`.

## [0.2.0] - 2026-12-02

### Ditambahkan

- Ingest error `POST /api/v1/error-events` dengan token per service, deduplikasi `event_id`, validasi payload, dan rate limit.
- Tabel SQLite `service_tokens`, `issues`, dan `error_events`; fingerprint grouping, status open/resolved, regresi, dan retensi event 30 hari.
- CLI `observust token create|list|revoke` dengan token hanya ditampilkan sekali dan disimpan sebagai hash.
- Halaman **Errors** dengan daftar issue, stack trace, context, breadcrumbs, release, trace/request ID, resolusi, dan tautan log lokal.
- Notifikasi webhook dan Telegram untuk issue baru, regresi, service Down, dan pemulihan.
- [docs/errors.md](errors.md), [ADR 0007](decisions/0007-push-error-ingest.md), dan contoh curl/Node/Python.
- Migrasi SQLite v2 dan pengujian ingest/deduplikasi/regresi/token (19 tes).

### Diubah

- Versi produk menjadi `0.2.0`; unit systemd membaca `/etc/observust/notifications.env`.
- Dashboard menampilkan navigasi **Errors**.
- README diselaraskan dengan nama Observust, URL installer dan image GHCR, perintah CLI, serta jalur config Docker.
- Manifest GHCR publik `linux/amd64`/`linux/arm64` diterbitkan untuk `v0.1.0`.
- Path contoh config Docker di [install.md](install.md) diperbaiki menjadi `packaging/config.docker.toml`.

## [0.1.0] - 2026-12-02

### Ditambahkan

- Binary standalone `observust` dengan perintah `run`, `doctor`, `--probe-http`, `--config`, dan `--version`.
- Kolektor metrik host per detik: CPU, RAM, disk per mount, dan laju jaringan per interface, dengan buffer live 300 sampel.
- Health check HTTP dari konfigurasi: timeout, redirect `none`, batas 8 probe paralel, transisi dua gagal menjadi **Down**, dan pemulihan satu sukses.
- Histori SQLite bundled 3.54.1: WAL, migrasi `user_version`, bucket 30 detik, hasil check, transisi status, retensi, dan checkpoint saat shutdown.
- Adapter log journald (`journalctl`) dan Docker Engine (Bollard): pencarian, filter level/kata kunci, paginasi cursor, hasil parsial, dan Live Tail per sumber.
- Adapter proses Docker melalui event Engine dan systemd melalui D-Bus/zbus.
- REST API v1, SSE dengan snapshot/revisi/keepalive/kapasitas, halaman healthz, dan UI React + TanStack Router + uPlot yang tertanam dengan `rust-embed`.
- Halaman Ringkasan, Layanan, dan Logs dengan scope, rentang waktu, status live, detail entri, jeda Live Tail, dan alur **Lihat log**.
- Contoh `examples/config.toml`, konfigurasi lokal `examples/config.local.toml`, unit `packaging/observust.service`, dan `Makefile` build/test/lint.
- Lint frontend Biome 2.6 dan typecheck TypeScript 7 pada `make check`.
- Tes domain, konfigurasi, redaksi, parser log, agregasi metrik, storage, dan paginasi (14 tes).
- [ADR](decisions/README.md) 0001–0004, [TODO](TODO.md), dan target sumber daya [SPEC §9](spec/SPEC.md#9-anggaran-lightweight-dan-performa).
- Installer systemd `install.sh`: checksum SHA256, user/direktori/config, doctor sebagai user service, rollback, upgrade, uninstall, `--purge`, dan `--no-systemd`.
- Workflow rilis GitHub Actions `x86_64`/`aarch64`, tarball, checksum, installer yang dirender, dan GitHub Release.
- Workflow CI Rust/frontend/shellcheck serta image Docker multi-arch dan publish GHCR.
- `compose.yaml`, config Docker, [docs/install.md](install.md), [ADR 0005](decisions/0005-installer-systemd.md), dan [ADR 0006](decisions/0006-docker-multiarch.md).
- Lisensi MIT, `SECURITY.md`, URL repo `krisnaepras/observust`, dan label OCI image.

### Diubah

- `SPEC.md` dipindah ke `docs/spec/SPEC.md` dan `DESIGN.md` ke `docs/design/DESIGN.md`.
- README memuat mulai cepat, deployment systemd, batas verifikasi, dan hasil ukur lokal.
- README, DESIGN, dan AGENTS menjadikan anggaran sumber daya sebagai batas rilis.
- Nama produk, binary, service, user, path config/data, environment installer, dan image Docker diseragamkan menjadi **Observust**.
- Port default `listen` menjadi `127.0.0.1:61234`, di luar port framework umum dan rentang ephemeral Linux.

### Diperbaiki

- Cursor paginasi log sekarang memakai entri terakhir yang dikembalikan, sehingga halaman berikutnya tidak melewati hasil yang cocok.
- Pesan log dipotong pada 16 KiB dengan penanda, termasuk batas karakter UTF-8.
- Redaksi URL menangani varian nama parameter seperti `X-Api-Key` dan `access_token`.
- Pemeriksaan SQLite dibundel agar build tidak bergantung pada `libsqlite3` sistem.
- WAL di-checkpoint saat shutdown dan antrean histori dikuras sebelum proses berhenti.
- SSE ditutup saat shutdown sehingga proses tidak menunggu klien live; scope snapshot dan sumber SSE divalidasi.
- Rendering installer rilis tidak lagi menimpa nilai pembanding repo dan versi.
- Sidecar checksum memakai format `sha256sum` standar sehingga dapat diverifikasi dengan `sha256sum -c`.
- Dashboard menampilkan nama zona waktu aktif di dekat scope dan waktu data.
