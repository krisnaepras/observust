# Monitoring Rust

Monitoring internal untuk **VPS Linux, layanan HTTP, dan log Docker atau systemd**. Satu service Rust per VPS mengumpulkan data dan menyajikan dashboard. Operator dapat melihat layanan mana yang terganggu, memeriksa kondisi host, dan membuka log di sekitar kejadian.

**Status proyek** — perencanaan v1.1 selesai, implementasi belum dimulai. Status dan langkah berikutnya ada di [docs/TODO.md](docs/TODO.md); perubahan terakhir di [docs/CHANGELOG.md](docs/CHANGELOG.md). Perintah instalasi ditambahkan saat binary tersedia.

**Target sumber daya** — lightweight dan high performance: satu binary tanpa database eksternal, buffer berbatas, jalur live terpisah dari histori, dan aset UI tertanam. Anggaran RSS, CPU, startup, ukuran binary, bundle, dan disk ada di [SPEC §9](docs/spec/SPEC.md#9-anggaran-lightweight-dan-performa).

## Yang dibangun pada versi pertama

| Area | Kemampuan |
| --- | --- |
| **Ringkasan** | Kondisi layanan dan grafik CPU, RAM, disk, serta jaringan. Sampel host diperbarui setiap detik. |
| **Layanan** | Health check HTTP, waktu respons, riwayat gangguan, dan perubahan status proses yang dilaporkan Docker atau systemd. |
| **Logs** | Cari log per project dan service, filter waktu dan level jika tersedia, serta ikuti baris baru lewat **Live Tail**. Dari gangguan layanan, buka log terkait dengan satu tindakan. |
| **Deployment** | Satu binary Linux untuk kolektor, Axum, API, dan dashboard. SQLite menyimpan histori di disk lokal. Beberapa aplikasi dan microservice pada satu VPS berbagi instalasi yang sama. |

Dashboard menerima data baru dari Axum melalui **Server-Sent Events (SSE)**. Event proses dan log ditampilkan setelah diterima. Health HTTP baru diketahui ketika permintaan check selesai atau timeout. Riwayat metrik disimpan terpisah dalam agregat 30 detik dengan retensi awal 7 hari.

## Integrasi project

Instal monitoring **sekali per VPS**. Untuk menambah project, tambahkan satu blok layanan di konfigurasi pusat, jalankan `monitoring-rust doctor`, lalu restart **service monitoring** supaya membaca konfigurasi baru.

| Project yang sudah berjalan | Data untuk mendaftarkannya |
| --- | --- |
| Website atau API | `project_id`, `service_id`, dan URL yang ingin dicek. Pakai endpoint `/health` jika sudah tersedia. |
| Docker Compose | Nama project Compose dan nama service. Monitoring menggunakan label bawaan Compose melalui Docker Engine yang sudah diotorisasi. |
| systemd atau Docker yang sudah memakai journald | Nama unit systemd atau nama container yang tercatat di journal. |
| Aplikasi yang perlu melaporkan error · tahap 2 | Endpoint HTTP JSON dan token khusus service. Aplikasi dapat memakai HTTP client yang sudah dimilikinya. |

Monitoring URL dapat dipakai sendiri. Tambahkan sumber log ketika tersedia. Nama tampilan, environment, interval, dan ID target mempunyai nilai bawaan. Project yang sudah menyediakan URL atau menulis ke sumber log yang didukung dapat diintegrasikan lewat konfigurasi monitoring. Lihat [SPEC.md](docs/spec/SPEC.md) untuk contoh setiap jalur.

## Stack

- **Server dan kolektor** — satu package Cargo dengan Tokio, Axum, tower-http, sysinfo, dan reqwest. Integrasi Linux menggunakan journalctl, Bollard, dan zbus untuk sumber yang dikonfigurasi.
- **Penyimpanan** — SQLite lokal melalui tokio-rusqlite, dengan satu jalur tulis. Log mentah tetap disimpan oleh sumber masing-masing.
- **Dashboard** — React, TypeScript, TanStack Router, Vite, dan uPlot. Aset build ditanam di binary dengan rust-embed dan disajikan oleh Axum. Node.js digunakan untuk build frontend.

## Dokumen repositori

Mulai dari [docs/README.md](docs/README.md) untuk indeks dan aturan pemeliharaannya.

| Dokumen | Kapan dibaca |
| --- | --- |
| [docs/spec/SPEC.md](docs/spec/SPEC.md) | Saat menentukan cakupan, perilaku, kontrak data, dan syarat penerimaan. |
| [docs/design/DESIGN.md](docs/design/DESIGN.md) | Saat merancang arsitektur, memilih implementasi, atau menentukan penempatan dan interaksi antarmuka. |
| [docs/decisions/README.md](docs/decisions/README.md) | Saat mempertanyakan atau mengganti keputusan arsitektur. |
| [docs/TODO.md](docs/TODO.md) | Sebelum memulai pekerjaan dan setelah menyelesaikannya. |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | Saat mencari perubahan terakhir atau menyiapkan rilis. |
| [AGENTS.md](AGENTS.md) | Sebelum mengubah kode, integrasi, pengujian, atau komponen UI. |

## Urutan implementasi

Rilis berjalan bertahap: **Standalone** (metrik, status, dan log), **Errors**, lalu **Hub dan agent**. Cakupan tiap tahap ada di [SPEC §1](docs/spec/SPEC.md#1-tujuan-dan-cakupan); progres dan pekerjaan berikutnya ada di [TODO](docs/TODO.md).
