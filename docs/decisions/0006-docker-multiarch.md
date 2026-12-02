# 0006 · Image Docker multi-arch sebagai kanal sekunder

- Status: Diterima
- Tanggal: 2026-12-02
- Cakupan: distribusi
- Rujukan: [install.md](../install.md) · [Dockerfile](../../Dockerfile)

## Konteks

Sebagian operator lebih memilih Docker daripada memasang service systemd. Produk membutuhkan akses host untuk journald, D-Bus systemd, Docker Engine, dan sebagian metrik. Image harus tersedia untuk `amd64` dan `arm64` tanpa memaksa pengguna build sendiri.

## Keputusan

Publikasikan image OCI multi-arch di GHCR melalui GitHub Actions, dengan config default yang menggunakan `network_mode: host` dan mount read-only untuk journald, D-Bus, `/etc/machine-id`, serta Docker socket. Sertakan `compose.yaml`, `config.docker.toml`, dan healthcheck.

Instalasi native tetap menjadi kanal utama. Docker adalah kanal sekunder dengan batas yang didokumentasikan: metrik disk mengikuti mount container dan akses Docker socket setara root.

## Konsekuensi

- Image berjalan sebagai root di dalam container untuk akses host; operator harus membatasi capability dan mount.
- Container tanpa mount journal/D-Bus hanya dapat memantau HTTP dan metrik host yang tersedia di namespace tersebut.
- GHCR harus publik atau pengguna harus login; visibility paket perlu diatur setelah publish pertama.
- Ukuran image lebih besar karena `systemd`/`journalctl` dan `curl` disertakan untuk healthcheck.
- Uji image multi-arch dan compose ditambahkan sebagai pekerjaan verifikasi lapangan.
