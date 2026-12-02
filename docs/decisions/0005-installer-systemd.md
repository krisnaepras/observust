# 0005 · Distribusi lewat installer systemd dan GitHub Releases

- Status: Diterima
- Tanggal: 2026-12-02
- Cakupan: instalasi dan rilis
- Rujukan: [install.md](../install.md) · [README](../../README.md)

## Konteks

Produk adalah satu binary Rust yang harus berjalan sebagai service systemd, membaca journal/D-Bus, dan memiliki user, config, serta database sendiri. Pengguna operator perlu satu perintah instalasi. Opsi yang dipertimbangkan: `cargo install`, `cargo-dist`, npm, paket `.deb`/`.rpm`, installer khusus, dan Docker.

- `cargo install` membutuhkan Rust dan build dari source.
- `cargo-dist` menghasilkan arsip dan installer generik, tetapi installer-nya menaruh binary di direktori user dan tidak dapat menjalankan logika kustom seperti membuat user, unit systemd, config, atau upgrade ber-rollback.
- npm menambahkan Node dan rantai pasok baru untuk produk yang bukan aplikasi Node.
- Docker membutuhkan mount journald/D-Bus/socket Docker yang setara akses root.
- `.deb`/`.rpm` cocok sebagai kanal tambahan, tetapi belum menjangkau semua distro pada rilis pertama.

## Keputusan

Gunakan `install.sh` khusus yang dirender oleh workflow rilis dengan nama repo GitHub, diunggah bersama tarball `x86_64`/`aarch64`, checksum SHA256, dan unit systemd. Installer menangani user, direktori, config awal, doctor, upgrade dengan backup binary, uninstall, dan `--purge`.

`cargo-dist`, npm, dan Docker tidak menjadi kanal utama.

## Konsekuensi

- Repositori harus publik atau memakai host rilis internal yang dapat diakses installer.
- Script installer harus diuji dengan shellcheck, `bash -n`, arsip lokal, dan matriks distro di CI/VM.
- Checksum melindungi unduhan yang rusak, tetapi signature artefak dan repo paket bertanda tangan masih pekerjaan lanjutan.
- Paket `.deb`/`.rpm` dapat ditambahkan tanpa mengubah kontrak installer.
