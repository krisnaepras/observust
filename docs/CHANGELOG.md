# Changelog

Perubahan penting untuk operator dan kontributor. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan versi mengikuti [SemVer](https://semver.org/lang/id/). Rilis `0.x` menandai implementasi standalone; `1.0.0` ditetapkan setelah seluruh kriteria [SPEC §8](spec/SPEC.md#8-kriteria-penerimaan-versi-pertama) terbukti.

## [Unreleased]

### Ditambahkan

- `install.sh` untuk instalasi systemd: verifikasi SHA256, pembuatan user/direktori/config, unit systemd, doctor sebagai user service, rollback binary, upgrade, uninstall, `--purge`, dan `--no-systemd`.
- Workflow rilis GitHub Actions untuk `x86_64`/`aarch64`, tarball, checksum, dan `install.sh` yang dirender dengan nama repo.
- Workflow CI untuk Rust, frontend, shellcheck installer, dan `bash -n`.
- Image Docker multi-arch `linux/amd64`/`linux/arm64` dengan healthcheck, `compose.yaml`, config Docker, dan publish GHCR.
- [docs/install.md](install.md), [ADR 0005](decisions/0005-installer-systemd.md), dan [ADR 0006](decisions/0006-docker-multiarch.md).
- Lisensi MIT, `SECURITY.md`, URL repo `krisnaepras/observust`, dan label OCI image.

### Diubah

- Nama produk, binary, service, user, path config/data, environment installer, dan image Docker diseragamkan menjadi **Observust**.
- Port default `listen` menjadi `127.0.0.1:61234` agar tidak bertabrakan dengan port umum framework (8080, 3000, 5173, 8000) dan berada di luar rentang ephemeral Linux.

### Diperbaiki

- Rendering installer rilis tidak lagi menimpa nilai pembanding repo dan versi.
- Dashboard menampilkan nama zona waktu aktif di dekat scope dan waktu data.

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

### Diubah

- `SPEC.md` dipindah ke `docs/spec/SPEC.md` dan `DESIGN.md` ke `docs/design/DESIGN.md`.
- README memuat mulai cepat, deployment systemd, batas verifikasi, dan hasil ukur lokal.
- README, DESIGN, dan AGENTS menjadikan anggaran sumber daya sebagai batas rilis.

### Diperbaiki

- Cursor paginasi log sekarang memakai entri terakhir yang dikembalikan, sehingga halaman berikutnya tidak melewati hasil yang cocok.
- Pesan log dipotong pada 16 KiB dengan penanda, termasuk batas karakter UTF-8.
- Redaksi URL menangani varian nama parameter seperti `X-Api-Key` dan `access_token`.
- Pemeriksaan SQLite dibundel agar build tidak bergantung pada `libsqlite3` sistem.
- WAL di-checkpoint saat shutdown dan antrean histori dikuras sebelum proses berhenti.
- SSE ditutup saat shutdown sehingga proses tidak menunggu klien live; scope snapshot dan sumber SSE divalidasi.
