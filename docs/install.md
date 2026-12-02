# Instalasi

## Satu perintah

Setelah repo dipublikasikan, ganti `OWNER` dengan organisasi/user GitHub:

```bash
curl -fsSL https://github.com/OWNER/monitoring-rust/releases/latest/download/install.sh | sudo bash
```

Aktifkan service setelah config diisi:

```bash
curl -fsSL https://github.com/OWNER/monitoring-rust/releases/latest/download/install.sh \
  | sudo bash -s -- --start
```

Installer yang diunduh dari halaman Releases sudah memuat nama repo dan tag rilis. Installer dari rilis `v0.1.0` akan memasang `v0.1.0`; gunakan halaman Releases terbaru untuk versi terbaru. URL di atas hanya perlu disesuaikan sekali saat repo pertama kali dipublikasikan.

## Yang dilakukan installer

1. Mendeteksi `x86_64` atau `aarch64` dan mengunduh tarball rilis.
2. Memverifikasi checksum SHA256 sebelum mengekstrak.
3. Memasang binary ke `/usr/local/bin`, membuat user sistem `monitoring-rust`, direktori config/data, dan unit systemd.
4. Menulis config awal **hanya jika belum ada**.
5. Menjalankan `doctor` sebagai user service. Service tidak dijalankan kecuali `--start` atau sebelumnya sudah aktif.
6. Menghentikan service saat upgrade, mencadangkan binary lama ke `monitoring-rust.bak`, lalu me-restart jika sebelumnya aktif.

Installer tidak menambahkan user ke grup `docker` otomatis karena akses socket Docker setara root. Tambahkan lewat drop-in systemd secara eksplisit bila diperlukan.

## Opsi

| Opsi | Fungsi |
| --- | --- |
| `--repo OWNER/REPO` | Repo sumber rilis; dipakai saat menguji installer dari source. |
| `--version 0.1.0` | Pasang tag tertentu, bukan `latest`. |
| `--start` | `systemctl enable --now` setelah doctor berhasil. |
| `--prefix PATH` | Lokasi binary selain `/usr/local`. |
| `--no-systemd` | Hanya pasang binary; tidak membuat user/config/unit. Cocok untuk pengujian. |
| `--archive PATH` | Pakai tarball lokal dan `PATH.sha256`, tanpa jaringan. |
| `--uninstall` | Hentikan service, hapus binary dan unit; config/data dipertahankan. |
| `--purge` | Dengan `--uninstall`: hapus config, database, dan user yang dibuat installer. |
| `--dry-run` | Cetak rencana tanpa mengubah sistem. |

Contoh pengujian lokal:

```bash
./install.sh --archive ./monitoring-rust-x86_64-unknown-linux-gnu.tar.gz \
  --no-systemd --prefix "$HOME/.local"
```

## Setelah instalasi

```bash
sudoedit /etc/monitoring-rust/config.toml
sudo monitoring-rust doctor --config /etc/monitoring-rust/config.toml
sudo systemctl enable --now monitoring-rust
```

Default dashboard: `http://127.0.0.1:61234`. Untuk akses jarak jauh gunakan SSH tunnel atau reverse proxy HTTPS dengan autentikasi operator. Jangan membuka port ini langsung ke internet.

Config awal berisi host id dari hostname, database di `/var/lib/monitoring-rust/monitor.db`, retensi 7 hari, dan belum ada layanan. Tambahkan `[[services]]` sesuai [SPEC §2](spec/SPEC.md#2-identitas-konfigurasi-dan-akses) sebelum mengaktifkan service.

## Upgrade

Jalankan installer yang sama. Config dan database tidak disentuh. Binary lama disimpan sebagai `/usr/local/bin/monitoring-rust.bak`; service di-restart hanya jika sebelumnya aktif atau `--start` diberikan.

## Uninstall

```bash
sudo bash install.sh --uninstall
# atau hapus config/database/user juga:
sudo bash install.sh --uninstall --purge
```

Jika instalasi memakai `--prefix` non-default, sertakan `--prefix` yang sama saat uninstall.

Installer yang dipakai harus versi yang sama dengan yang dirender dari repo; jika tidak, gunakan `curl .../install.sh | sudo bash -s -- --uninstall`.

## Docker

Image tersedia multi-arch di GHCR untuk `linux/amd64` dan `linux/arm64` (setelah repo dan paket GHCR dipublikasikan):

```bash
docker pull ghcr.io/OWNER/monitoring-rust:latest
cp examples/config.docker.toml config.toml
docker compose up -d
```

Compose memakai `network_mode: host`, volume data `/data`, dan mount read-only untuk journald, D-Bus, serta Docker socket. Dashboard tersedia di `http://127.0.0.1:61234`.

Untuk menguji image tanpa systemd host, cukup jalankan container dengan config yang tidak memakai sumber journal/D-Bus:

```bash
docker run --rm --network host   -v "$PWD/config.toml:/etc/monitoring-rust/config.toml:ro"   -v monitoring-data:/data   ghcr.io/OWNER/monitoring-rust:latest
```

Catatan penting:

- Container berjalan sebagai root karena akses journald/Docker socket membutuhkan izin host. `cap_drop: ALL`, `read_only`, dan `no-new-privileges` sudah disetel di Compose; socket Docker tetap setara akses root.
- Metrik CPU/RAM dan jaringan mengikuti namespace host dengan `network_mode: host`; metrik disk mengikuti mount yang terlihat container. Untuk metrik host lengkap dan isolasi terbaik, gunakan instalasi native.
- Image GHCR harus diberi visibilitas publik agar bisa ditarik tanpa login; jika privat, lakukan `docker login ghcr.io`.
- Mount journald/D-Bus hanya tersedia pada host Linux dengan systemd. Pada host tanpa systemd, gunakan config tanpa sumber tersebut atau native installer.
- Untuk log Docker, tambahkan `[[services.logs]]` dengan `kind = "docker"`; socket sudah dimount.

## Verifikasi manual

Unduh tarball dan checksum dari halaman Releases:

```bash
sha256sum -c monitoring-rust-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -tzf monitoring-rust-x86_64-unknown-linux-gnu.tar.gz
```

Isi arsip: binary `monitoring-rust`, unit `monitoring-rust.service`, dan README. Tidak ada config atau script tambahan.

## Kompatibilitas

- Linux glibc (Ubuntu 22.04+, Debian 12+, Rocky 9+), `x86_64` dan `aarch64`.
- Binary musl belum tersedia.
- systemd diperlukan untuk mode system-wide. Tanpa systemd gunakan `--no-systemd`.
- Docker Engine dan journald bersifat opsional; `doctor` menunjukkan sumber yang belum tersedia.

## Troubleshooting

| Gejala | Tindakan |
| --- | --- |
| `systemd tidak aktif` | Gunakan `--no-systemd` atau jalankan di host dengan systemd. |
| `doctor gagal` | Periksa config dan izin `/etc/monitoring-rust` serta `/var/lib/monitoring-rust`; jalankan `monitoring-rust doctor --config ...` manual. |
| Port 61234 dipakai | Ubah `[server].listen` di config. |
| Log journald kosong | Pastikan user service ada di grup `systemd-journal` dan unit systemd yang dituju menulis ke journal. |
| Docker tidak terdeteksi | Tambahkan akses socket melalui drop-in systemd; jangan memberi akses kepada user yang tidak tepercaya. |
| Checksum gagal | Jangan lanjut; unduh ulang dari release resmi. |

## Proses rilis

Workflow `.github/workflows/release.yml` berjalan saat tag `v*` didorong:

1. build frontend, lalu binary `x86_64` dan `aarch64`;
2. buat tarball, checksum per arsip, dan `SHA256SUMS`;
3. render `install.sh` dengan nama repo;
4. unggah semuanya ke GitHub Release.

Workflow CI menjalankan fmt, clippy, test, lint/typecheck frontend, dan shellcheck installer.
