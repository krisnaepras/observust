# Observust

Observability untuk satu VPS Linux: metrik host, health check HTTP, dan log Docker atau systemd dalam satu dashboard realtime. Satu service Rust, SQLite lokal, dan UI React tertanam di dalam binary.

**Status proyek** — [`v0.2.0`](https://github.com/krisnaepras/observust/releases/tag/v0.2.0) sudah berjalan: metrik host live, health check HTTP, histori SQLite, pencarian log, Live Tail, error ingest bertoken, grouping issue, notifikasi webhook/Telegram, dan UI tertanam dalam satu binary. Status dan pekerjaan berikutnya ada di [docs/TODO.md](docs/TODO.md); perubahan terakhir di [docs/CHANGELOG.md](docs/CHANGELOG.md).

**Target sumber daya** — lightweight dan high performance: satu binary tanpa database eksternal, buffer berbatas, jalur live terpisah dari histori, dan aset UI tertanam. Anggaran RSS, CPU, startup, ukuran binary, bundle, dan disk ada di [SPEC §9](docs/spec/SPEC.md#9-anggaran-lightweight-dan-performa).

## Kemampuan

| Area | Kemampuan |
| --- | --- |
| **Ringkasan** | Kondisi layanan dan grafik CPU, RAM, disk, serta jaringan. Sampel host setiap detik, histori agregat 30 detik. |
| **Layanan** | Health check HTTP, latensi, riwayat hasil dan transisi, serta status proses Docker atau systemd. |
| **Errors** | Ingest error bertoken, deduplikasi event, grouping issue, stack trace, resolusi, dan notifikasi webhook/Telegram. |
| **Logs** | Pencarian journald atau Docker Engine, filter level dan kata kunci, paginasi cursor, hasil parsial, dan **Live Tail** per sumber. |
| **Deployment** | Satu binary Linux dengan UI React tertanam. SQLite lokal, retensi 7 hari, dan `doctor` baca-saja. |

Dashboard menerima data baru dari Axum melalui **Server-Sent Events (SSE)**. Event proses dan log diteruskan saat diterima. Riwayat metrik dan hasil check disimpan terpisah agar jalur live tidak menunggu penulisan disk.

## Error tracking

Backend mana pun dapat mengirim error ke hub lewat HTTP bertoken, tanpa SDK:

```bash
sudo observust token create --project shop --service api
curl -X POST https://hub.example.com/api/v1/error-events \
  -H "Authorization: Bearer ${OBSERVUST_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{"event_id":"evt-1","occurred_at":"2026-12-02T10:00:00Z","error_type":"DatabaseTimeout","message":"Query timeout"}'
```

Halaman **Errors** menampilkan issue, jumlah kejadian, stack trace, release, dan tautan ke log lokal. Alert `issue_new`, `issue_regression`, `service_down`, serta `service_up` dikirim ke webhook atau Telegram. Panduan lengkap: [docs/errors.md](docs/errors.md).

## Mulai cepat

### Opsi 1 — Installer systemd

```bash
curl -fsSL https://github.com/krisnaepras/observust/releases/latest/download/install.sh | sudo bash
```

Installer memverifikasi checksum SHA256, memasang binary ke `/usr/local/bin/observust`, membuat user sistem `observust`, direktori config/data, dan unit systemd. Config awal ditulis hanya jika belum ada; service tidak dijalankan sampai config diisi.

```bash
sudoedit /etc/observust/config.toml
sudo observust doctor --config /etc/observust/config.toml
sudo systemctl enable --now observust
```

Tambahkan `--start` agar installer mengaktifkan service setelah `doctor` berhasil:

```bash
curl -fsSL https://github.com/krisnaepras/observust/releases/latest/download/install.sh \
  | sudo bash -s -- --start
```

Dashboard tersedia di `http://127.0.0.1:61234`.

| Opsi installer | Fungsi |
| --- | --- |
| `--version 0.1.0` | Pasang tag tertentu, bukan `latest`. |
| `--start` | Aktifkan dan jalankan service setelah `doctor` berhasil. |
| `--no-systemd` | Hanya pasang binary; tanpa user, config, dan unit systemd. |
| `--prefix PATH` | Lokasi binary selain `/usr/local`. |
| `--dry-run` | Cetak rencana tanpa mengubah sistem. |
| `--uninstall [--purge]` | Hentikan service dan hapus binary/unit; `--purge` juga menghapus config, database, dan user. |

Daftar opsi lengkap, upgrade, dan troubleshooting ada di [docs/install.md](docs/install.md).

### Opsi 2 — Docker Compose

```bash
cp packaging/config.docker.toml config.toml
docker compose up -d
```

Image multi-arch `ghcr.io/krisnaepras/observust:latest` tersedia untuk `linux/amd64` dan `linux/arm64`. Compose memakai `network_mode: host`, volume data `/data`, dan mount read-only untuk journald, D-Bus, serta Docker socket.

Container berjalan sebagai root karena akses journald dan Docker socket memerlukan izin host. Metrik disk mengikuti mount yang terlihat container; untuk metrik host lengkap dan isolasi terbaik, gunakan instalasi native. Detail ada di [docs/install.md#docker](docs/install.md#docker).

### Opsi 3 — Coba dari source

Prasyarat: Rust stable (dikunci di `rust-toolchain.toml`), Node.js 24+, dan npm.

```bash
make build
./target/release/observust doctor --config examples/config.local.toml
./target/release/observust run --config examples/config.local.toml
```

Config lokal memakai database `/tmp/observust/monitor.db` dan health check ke endpoint `healthz` sendiri, sehingga bisa dicoba tanpa root. Adapter journald/systemd memerlukan host Linux dengan systemd; Docker bersifat opsional.

## Pemakaian

| Perintah | Fungsi |
| --- | --- |
| `observust run [--config PATH]` | Jalankan kolektor, API, SSE, dan dashboard. |
| `observust doctor [--probe-http] [--config PATH]` | Periksa config, direktori data, akses Docker/journald/unit systemd, dan opsional satu probe HTTP per target. |
| `observust --version`, `observust --help` | Tampilkan versi atau bantuan. |

Tanpa `--config`, konfigurasi dibaca dari `MONITOR_CONFIG` atau `/etc/observust/config.toml`. Config divalidasi sebelum perintah berjalan; `doctor` bersifat baca-saja dan meredaksi rahasia dari output.

Dashboard memiliki tiga halaman: **Ringkasan** (metrik host), **Layanan** (health check dan status proses), serta **Logs** (pencarian, filter, paginasi, dan Live Tail). Status koneksi realtime ditampilkan jelas; data histori tetap dapat dibuka saat koneksi live terputus.

### Konfigurasi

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

Konfigurasi divalidasi saat startup dan oleh `doctor`. Perubahan konfigurasi dibaca setelah service monitoring direstart.

## Instalasi manual systemd

Alternatif jika tidak memakai installer:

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

## Keamanan

Default listen adalah loopback. Untuk akses jarak jauh, gunakan SSH tunnel atau reverse proxy tepercaya dengan HTTPS dan autentikasi operator. Repositori ini belum memiliki autentikasi aplikasi; binding ke alamat non-loopback hanya aman di belakang proxy yang menerapkan kebijakan akses. `doctor` mencetak peringatan untuk bind non-loopback.

Jangan membuka dashboard langsung ke internet. Laporkan kerentanan sesuai [SECURITY.md](SECURITY.md), bukan lewat issue publik.

## Pengembangan

```bash
make check     # fmt + clippy + cargo test + shellcheck installer + lint/typecheck frontend
make web       # npm ci + build produksi frontend
make test
```

Untuk UI saat pengembangan:

```bash
# terminal 1
cargo run --locked -- run --config examples/config.local.toml
# terminal 2
cd web && npm run dev
```

Vite mem-proxy `/api` ke `127.0.0.1:61234`. Halaman memakai TanStack Router, React, dan uPlot; build produksi disajikan oleh Axum melalui `rust-embed`. Lint frontend memakai Biome karena `typescript-eslint` belum mendukung TypeScript 7.

Urutan build penting: aset frontend harus dibangun sebelum `cargo build` agar tertanam di binary. `make build` menangani keduanya; `build.rs` hanya menyediakan placeholder agar `cargo test` tidak gagal saat `web/dist` belum ada.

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

## Batas verifikasi v0.2.0

- Adapter journald diuji dengan fixture `journalctl`; belum diuji terhadap journald asli yang berisi ribuan entri.
- Adapter Docker Engine dan systemd sudah dikompilasi dan diuji tipe, tetapi belum dijalankan pada host dengan daemon Docker atau systemd aktif.
- Live Tail, paginasi cursor, filter level/kata kunci, dan hasil parsial diuji lokal; redeploy Compose dan reconnect sumber nyata menunggu verifikasi lapangan.
- Autentikasi aplikasi, log remote/agent, dan Hub-Agent belum termasuk rilis ini.
- Notifikasi email belum tersedia; webhook dan Telegram sudah aktif.

## Dokumen repositori

Mulai dari [docs/README.md](docs/README.md) untuk indeks dan aturan pemeliharaannya.

| Dokumen | Kapan dibaca |
| --- | --- |
| [docs/errors.md](docs/errors.md) | Integrasi error tracking, token, dan notifikasi. |
| [docs/install.md](docs/install.md) | Instalasi systemd, Docker, upgrade, uninstall, dan troubleshooting. |
| [docs/spec/SPEC.md](docs/spec/SPEC.md) | Cakupan, perilaku, kontrak data/API, dan kriteria penerimaan. |
| [docs/design/DESIGN.md](docs/design/DESIGN.md) | Arsitektur Rust, adapter sumber, kapasitas, layout, dan interaksi UI. |
| [docs/decisions/README.md](docs/decisions/README.md) | Keputusan arsitektur dan riwayat penggantiannya. |
| [docs/TODO.md](docs/TODO.md) | Pekerjaan yang sedang berjalan dan verifikasi lapangan. |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | Riwayat perubahan per rilis. |
| [SECURITY.md](SECURITY.md) | Cara melaporkan kerentanan dan catatan keamanan. |
| [AGENTS.md](AGENTS.md) | Sebelum mengubah kode, integrasi, pengujian, atau komponen UI. |

Rilis berjalan bertahap: **Standalone** (metrik, status, dan log), **Errors**, lalu **Hub dan agent**. Cakupan tiap tahap ada di [SPEC §1](docs/spec/SPEC.md#1-tujuan-dan-cakupan); progres ada di [TODO](docs/TODO.md).

## Lisensi

MIT. Lihat [LICENSE](LICENSE).
