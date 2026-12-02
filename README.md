# Observust

[![CI](https://github.com/krisnaepras/observust/actions/workflows/ci.yml/badge.svg)](https://github.com/krisnaepras/observust/actions/workflows/ci.yml)
[![Release](https://github.com/krisnaepras/observust/actions/workflows/release.yml/badge.svg)](https://github.com/krisnaepras/observust/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Monitoring internal untuk **VPS Linux, layanan HTTP, dan log Docker atau systemd**. Satu service Rust per VPS mengumpulkan data dan menyajikan dashboard. Operator dapat melihat layanan mana yang terganggu, memeriksa kondisi host, dan membuka log di sekitar kejadian.

**Status proyek** — [`v0.1.0`](https://github.com/krisnaepras/observust/releases/tag/v0.1.0) standalone sudah berjalan: metrik host live, health check HTTP, histori SQLite, pencarian log, Live Tail, dan UI tertanam dalam satu binary. Status dan pekerjaan berikutnya ada di [docs/TODO.md](docs/TODO.md); perubahan terakhir di [docs/CHANGELOG.md](docs/CHANGELOG.md).

**Target sumber daya** — lightweight dan high performance: satu binary tanpa database eksternal, buffer berbatas, jalur live terpisah dari histori, dan aset UI tertanam. Anggaran RSS, CPU, startup, ukuran binary, bundle, dan disk ada di [SPEC §9](docs/spec/SPEC.md#9-anggaran-lightweight-dan-performa).

## Kemampuan

| Area | Kemampuan |
| --- | --- |
| **Ringkasan** | Kondisi layanan dan grafik CPU, RAM, disk, serta jaringan. Sampel host setiap detik, histori agregat 30 detik. |
| **Layanan** | Health check HTTP, latensi, riwayat hasil dan transisi, serta status proses Docker atau systemd. |
| **Logs** | Pencarian journald atau Docker Engine, filter level dan kata kunci, paginasi cursor, hasil parsial, dan **Live Tail** per sumber. |
| **Deployment** | Satu binary Linux dengan UI React tertanam. SQLite lokal, retensi 7 hari, dan `doctor` baca-saja. |

Dashboard menerima data baru dari Axum melalui **Server-Sent Events (SSE)**. Event proses dan log diteruskan saat diterima. Riwayat metrik dan hasil check disimpan terpisah agar jalur live tidak menunggu penulisan disk.

## Instal

Rilis menyediakan installer systemd dengan verifikasi checksum, upgrade, dan uninstall:

```bash
curl -fsSL https://github.com/krisnaepras/observust/releases/latest/download/install.sh | sudo bash
```

Installer memasang binary, user, direktori, unit systemd, dan config awal. Service tidak dijalankan sampai config diisi; tambahkan `--start` jika ingin langsung mengaktifkannya. Detail opsi, upgrade, uninstall, dan troubleshooting ada di [docs/install.md](docs/install.md).

Docker multi-arch (`amd64`/`arm64`) tersedia untuk host Linux:

```bash
cp examples/config.docker.toml config.toml
docker compose up -d
```

Image GHCR dan catatan batas metrik host di container ada di [docs/install.md#docker](docs/install.md#docker).

## Build dari source

Prasyarat: Rust stable (dikunci di `rust-toolchain.toml`), Node.js 24+, dan npm. Untuk menjalankan adapter journald/systemd diperlukan host Linux dengan systemd; Docker bersifat opsional.

```bash
make build                 # build frontend lalu binary release
./target/release/observust doctor --config examples/config.local.toml
./target/release/observust run --config examples/config.local.toml
```

Buka `http://127.0.0.1:61234`. Konfigurasi lokal memakai database `/tmp/observust/monitor.db` dan health check ke endpoint `healthz` sendiri, sehingga bisa dicoba tanpa root. Untuk konfigurasi produksi, salin [examples/config.toml](examples/config.toml) ke `/etc/observust/config.toml` lalu sesuaikan path database dan daftar layanan. Tanpa `--config`, konfigurasi dibaca dari `MONITOR_CONFIG` atau `/etc/observust/config.toml`. Binary juga mendukung `--help` dan `--version`.

Default `listen` adalah `127.0.0.1:61234`, dipilih di luar port framework umum dan di luar rentang ephemeral Linux. Ubah `[server].listen` bila port tersebut sudah dipakai.

Urutan build penting: aset frontend harus dibangun sebelum `cargo build` agar tertanam di binary. `make build` menangani keduanya; `build.rs` hanya menyediakan placeholder agar `cargo test` tidak gagal saat `web/dist` belum ada.

## Konfigurasi

Satu blok `[[services]]` memuat identitas layanan dan minimal satu sumber: `[services.check]`, satu atau beberapa `[[services.logs]]`, atau keduanya. Contoh lengkap ada di [examples/config.toml](examples/config.toml).

```toml
[server]
listen = "127.0.0.1:61234"

[database]
path = "/var/lib/observust/monitor.db"
retention_days = 7

[host]
id = "vps-01"

[[services]]
project_id = "crm"
environment = "production"
service_id = "api"
name = "CRM API"

[services.check]
url = "http://127.0.0.1:3000/health"

[[services.logs]]
source_id = "crm-api-journal"
kind = "journal"
unit = "crm-api.service"
```

Sumber log:

| `kind` | Selector | Keterangan |
| --- | --- | --- |
| `journal` | `unit` atau `container` | Unit systemd dibaca dengan `journalctl`; container memakai `CONTAINER_NAME`. Status proses unit memakai D-Bus systemd. |
| `docker` | `container` atau `compose_project` + `compose_service` | Log dan event dari Docker Engine. Container dipetakan ulang saat redeploy. |

Konfigurasi divalidasi saat startup dan oleh `doctor`. `doctor` memeriksa direktori data, akses Docker, journald, unit systemd, dan opsional satu probe HTTP per target. Rahasia pada URL diredaksi dari output dan snapshot. Perubahan konfigurasi dibaca setelah service monitoring direstart.

## Deployment systemd

```bash
sudo install -m 0755 target/release/observust /usr/local/bin/
sudo useradd --system --home /var/lib/observust --shell /usr/sbin/nologin observust
sudo install -d -o observust -g observust /var/lib/observust
sudo install -d -o root -g observust /etc/observust
sudo install -m 0640 -o root -g observust examples/config.toml /etc/observust/config.toml
sudo install -m 0644 packaging/observust.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now observust
sudo journalctl -u observust -f
```

Unit contoh menjalankan proses sebagai user khusus, memberi akses baca `systemd-journal`, dan membatasi filesystem. Untuk Docker Engine, tambahkan grup `docker` sebagai drop-in (akses socket Docker setara dengan akses root) atau gunakan otorisasi Engine yang sesuai. Jangan memberi akses socket kepada user yang tidak tepercaya.

**Keamanan akses.** Default listen adalah loopback. Untuk akses jarak jauh, gunakan SSH tunnel atau reverse proxy tepercaya dengan HTTPS dan autentikasi operator. Repositori ini belum memiliki autentikasi aplikasi; binding ke alamat non-loopback hanya aman di belakang proxy yang menerapkan kebijakan akses. `doctor` mencetak peringatan untuk bind non-loopback.

## Pengembangan

```bash
make check     # fmt + clippy + cargo test + typecheck frontend
make web       # npm ci + build produksi frontend
make test
```

Untuk UI saat pengembangan:

```bash
# terminal 1
cargo run -- run --config examples/config.toml
# terminal 2
cd web && npm run dev
```

Vite mem-proxy `/api` ke `127.0.0.1:61234`. Halaman memakai TanStack Router, React, dan uPlot; build produksi disajikan oleh Axum melalui `rust-embed`. Lint frontend memakai Biome karena `typescript-eslint` belum mendukung TypeScript 7.

## Hasil ukur lokal

Diukur pada WSL2 Kali (12 vCPU, 7.6 GiB RAM) dengan satu layanan dan fixture log; **bukan** VPS target dan belum mewakili beban 20 layanan/100 log per detik.

| Area | Hasil | Anggaran |
| --- | --- | --- |
| Binary rilis | 15 MB | ≤ 25 MB |
| RSS idle | 14,6 MiB | ≤ 64 MiB |
| CPU | 0,1–0,3% satu core | ≤ 2% |
| Startup sampai `healthz` | 70 ms | ≤ 2 detik |
| Bundle UI | 125 KB gzip | ≤ 250 KB gzip |
| SQLite | 3.54.1 | ≥ 3.51.3 |

p95 latensi realtime, RSS pada beban penuh, dan pertumbuhan disk 7 hari belum diukur pada VPS target. Angka tersebut tetap menjadi kriteria rilis di [SPEC §9](docs/spec/SPEC.md#9-anggaran-lightweight-dan-performa).

## Batas verifikasi v0.1.0

- Adapter journald diuji dengan fixture `journalctl`; belum diuji terhadap journald asli yang berisi ribuan entri.
- Adapter Docker Engine dan systemd sudah dikompilasi dan diuji tipe, tetapi belum dijalankan pada host dengan daemon Docker atau systemd aktif.
- Live Tail, paginasi cursor, filter level/kata kunci, dan hasil parsial diuji lokal; redeploy Compose dan reconnect sumber nyata menunggu verifikasi lapangan.
- Autentikasi aplikasi, notifikasi, dan tahap Errors/Hub-Agent belum termasuk rilis ini.

## Dokumen repositori

Mulai dari [docs/README.md](docs/README.md) untuk indeks dan aturan pemeliharaannya.

| Dokumen | Kapan dibaca |
| --- | --- |
| [docs/install.md](docs/install.md) | Instalasi systemd, upgrade, uninstall, dan troubleshooting. |
| [docs/spec/SPEC.md](docs/spec/SPEC.md) | Cakupan, perilaku, kontrak data/API, dan kriteria penerimaan. |
| [docs/design/DESIGN.md](docs/design/DESIGN.md) | Arsitektur Rust, adapter sumber, kapasitas, layout, dan interaksi UI. |
| [docs/decisions/README.md](docs/decisions/README.md) | Keputusan arsitektur dan riwayat penggantiannya. |
| [docs/TODO.md](docs/TODO.md) | Pekerjaan yang sedang berjalan dan verifikasi lapangan. |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | Riwayat perubahan per rilis. |
| [AGENTS.md](AGENTS.md) | Sebelum mengubah kode, integrasi, pengujian, atau komponen UI. |

Rilis berjalan bertahap: **Standalone** (metrik, status, dan log), **Errors**, lalu **Hub dan agent**. Cakupan tiap tahap ada di [SPEC §1](docs/spec/SPEC.md#1-tujuan-dan-cakupan); progres ada di [TODO](docs/TODO.md).
