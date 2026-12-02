# Panduan kerja repositori

Panduan ini berlaku untuk seluruh repositori **Observust**. Produk ini adalah alat observasi Linux untuk operator internal. Satu VPS menjalankan satu service Observust yang melayani metrik, status layanan, log, API, dan dashboard realtime.

## Dokumen acuan

| Pertanyaan | Acuan |
| --- | --- |
| Apa tujuan produk dan bagaimana mulai bekerja? | [README.md](README.md) |
| Dokumen apa saja yang ada dan bagaimana merawatnya? | [docs/README.md](docs/README.md) |
| Apa yang harus dikerjakan berikutnya? | [docs/TODO.md](docs/TODO.md) |
| Apa perilaku yang harus dipenuhi dan bagaimana memverifikasinya? | [docs/spec/SPEC.md](docs/spec/SPEC.md) |
| Bagaimana arsitektur, integrasi, UI/UX, dan layout dibangun? | [docs/design/DESIGN.md](docs/design/DESIGN.md) |
| Mengapa keputusan arsitektur diambil dan apakah masih berlaku? | [docs/decisions/README.md](docs/decisions/README.md) |
| Perubahan apa yang sudah terjadi? | [docs/CHANGELOG.md](docs/CHANGELOG.md) |
| Bagaimana service dipasang dan dirilis? | [docs/install.md](docs/install.md) |
| Bagaimana backend mengirim error dan alert? | [docs/errors.md](docs/errors.md) |

## Dokumentasi hidup

Jika sebuah perubahan mengubah kontrak produk atau API, perbarui spesifikasi dan implementasi bersama. Jika mengubah alur operator atau layout, perbarui alasan dan keadaan interaksi di DESIGN.md. Ikuti cakupan tahap aktif dan hormati keputusan pengguna yang lebih baru.

Setiap perubahan yang selesai juga mencentang item di [TODO](docs/TODO.md) dan menambah entri `[Unreleased]` di [CHANGELOG](docs/CHANGELOG.md). Perubahan cakupan memperbarui SPEC §1 dan milestone TODO bersama. Keputusan arsitektur yang sulit dibalik mendapat ADR di [docs/decisions](docs/decisions/README.md); ADR yang sudah diterima tidak diedit, buat pengganti dengan nomor baru. Jangan menyalin daftar pekerjaan ke README atau dokumen lain; tautkan.

## Cara mengerjakan perubahan

1. Baca bagian SPEC.md dan DESIGN.md yang terkait. Identifikasi alur normal, kegagalan yang relevan, data lama, dan cara membuktikan hasilnya.
2. Periksa modul, tipe, library, dan praktik yang sudah ada. Lanjutkan pola yang terbukti sesuai. Buat adapter di batas integrasi yang memang berbeda, seperti journald dan Docker Engine.
3. Kerjakan perubahan secara end-to-end melalui entry point yang dipakai operator atau aplikasi. Untuk fitur UI, pastikan API, otorisasi, keadaan memuat, kesalahan, dan penyambungan ulang bekerja bersama.
4. Jalankan pemeriksaan yang relevan, lalu sebutkan hasilnya dan batas verifikasi. Jika source atau dependensi belum tersedia, laporkan bagian yang masih berupa rencana.

## Rust, integrasi, dan data

- Mulai dengan satu package Cargo dan modul yang jelas. Tempatkan aturan status, metrik, dan pemetaan layanan di modul domain. Handler Axum menangani akses, validasi, pemanggilan logika aplikasi, dan respons. Pisahkan I/O sumber dari logika domain agar perilakunya dapat diuji.
- Gunakan library resmi atau terpelihara untuk API Docker, systemd, HTTP, SSE, dan SQLite. Periksa versi API, fitur Cargo, versi minimum Rust, lisensi, dan advisory sebelum menambah dependensi. Catat permalink dari source yang secara langsung memengaruhi desain.
- Gunakan tipe domain untuk ID, status, satuan, cursor, dan timestamp. Kembalikan error bertipe saat ada pemulihan yang berbeda. Gunakan `Result` dan konteks yang membantu operator pada jalur produksi.
- Batasi antrean, waktu tunggu, ukuran payload, rentang kueri, dan kerja paralel. Pisahkan pekerjaan blocking dari executor Tokio. Ketika pekerjaan dihentikan, batalkan upstream yang terkait dan pastikan antrean keluar melalui mekanisme yang dapat diuji.
- Pertahankan perilaku realtime yang sudah disepakati. Event proses dan log diteruskan saat diterima. Metrik host disampling setiap detik. Penulisan histori berlangsung terpisah. Perlakukan koneksi putus, data kedaluwarsa, dan sampel yang hilang sebagai keadaan yang bisa dibedakan.
- Validasi scope dan ID sumber di server. Gunakan konfigurasi admin sebagai sumber target HTTP dan pemetaan container atau unit. Jalankan kueri SQL berparameter, tampilkan log sebagai teks, dan hindari mencatat rahasia pada log internal.
- Gunakan migrasi berversi untuk perubahan penyimpanan. Pertahankan data dan keputusan status pada restart jika kontraknya memerlukan itu. Periksa dampak retry, pengiriman ulang, transaksi yang gagal di tengah, dan proses yang berjalan bersamaan.

### Kesederhanaan dan penggunaan ulang

- Satu package Cargo menghasilkan satu binary rilis. Mulai dari fungsi atau tipe konkret. Ekstrak kode jika ada tanggung jawab dan kontrak yang benar-benar sama, misalnya validasi scope, transisi health check, filter log, atau pembentukan payload SSE.
- Gunakan `enum` untuk adapter log yang diketahui. Pertimbangkan trait sempit ketika ada kebutuhan substitusi nyata yang sulit diuji lewat fixture atau dua implementasi yang sudah bekerja. Pertahankan SQL di `storage` dan protokol HTTP di `http`.
- Gunakan `Arc` untuk snapshot bersama dan `Clone` untuk handle yang memang ringan. Tahan lock hanya saat membaca atau memutasi state lokal. Lepaskan sebelum `.await`, I/O, atau serialisasi besar. Utamakan `watch`, `broadcast`, dan `mpsc` bawaan sesuai kontrak di [DESIGN.md](docs/design/DESIGN.md).
- Jadikan satu fungsi domain sebagai rujukan untuk setiap aturan. Arahkan hasil HTTP melalui fungsi transisi yang sama di semua entry point. Gunakan filter dan normalisasi log bersama untuk pencarian dan Live Tail, dengan adapter menangani perbedaan format sumber.
- Pisahkan error operasional dari kegagalan konfigurasi. Startup mengembalikan pesan yang memuat field atau sumber bermasalah. Kerusakan satu sumber saat runtime ditampilkan pada sumber tersebut dan service monitoring tetap memberi data yang masih tersedia.
- Jika pengukuran menunjukkan bottleneck, catat skenario, ukuran data, dan metrik sebelum mengubah desain. Pertahankan pembuktian setelah optimasi. Pertimbangkan crate baru, cache, pooling, atau worker tambahan berdasarkan kebutuhan terukur.
- Anggaran sumber daya di [SPEC §9](docs/spec/SPEC.md#9-anggaran-lightweight-dan-performa) adalah batas rilis. Fitur baru harus muat dalam buffer, antrean, dan anggaran yang ada; jika tidak, ukur penyebabnya dan ajukan perubahan anggaran secara eksplisit.

### Integrasi antaraplikasi

- Pertahankan integrasi **satu blok konfigurasi per layanan**. URL check dan sumber log boleh dipasang terpisah. Gunakan endpoint, metadata Compose, dan log sumber yang sudah tersedia sebelum mengusulkan perubahan pada aplikasi yang dipantau.
- Pakai jalur parsing, validasi, katalog sumber, dan redaksi hasil yang sama untuk `doctor` dan startup. Sumber opsional yang belum terhubung menghasilkan diagnosis per layanan. Pengaturan inti yang tidak valid menghentikan startup dengan pesan yang menyebut field penyebabnya.
- Integrasi baru masuk lewat adapter yang sudah ada jika perbedaannya hanya cara memilih sumber. Untuk event aplikasi tahap 2, dokumentasikan HTTP JSON dan token per service agar bahasa atau framework aplikasi bebas dipilih.

## Antarmuka operator

- Setiap elemen punya pertanyaan atau aksi yang dilayani. Gunakan urutan **dampak layanan → bukti → tindakan**. Tautkan tindakan ke baris atau temuan yang memicunya.
- Posisikan scope, rentang waktu, zona waktu, dan kesegaran data sebelum hasil yang dipengaruhinya. Pertahankan scope saat berpindah halaman. Tampilkan keadaan **Live**, **Menyambung ulang**, dan data kedaluwarsa dengan teks yang jelas.
- Mulai dari HTML semantik dan komponen bersama. Pakai warna sebagai penguat label. Pertahankan fokus keyboard dan posisi baca ketika tabel atau log menerima pembaruan.
- Uji di desktop dan viewport sempit. Untuk grafik, sediakan satuan, ringkasan teks, dan informasi yang bisa dibaca melalui keyboard. Untuk log, verifikasi filter, Live Tail, jeda, hasil parsial, dan pemulihan koneksi.

## Pemeriksaan sebelum perubahan selesai

Jalankan toolchain dan perintah yang disediakan repositori pada tahap implementasinya. Pilih pengujian yang membuktikan perubahan dan menangkap regresi penting.

| Area | Pemeriksaan |
| --- | --- |
| Rust | `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, dan `cargo test --locked` setelah crate dan lockfile tersedia. Jalankan tes terarah selama mengerjakan perubahan, lalu pemeriksaan lengkap sebelum integrasi. |
| Frontend | Type check, lint, dan build produksi dari script frontend. Uji alur yang berubah di browser. |
| Integrasi sumber | Uji fixture untuk parsing dan kegagalan. Uji Docker atau systemd nyata ketika menyentuh adapter, lifecycle, reconnect, atau Live Tail. |
| Realtime dan kapasitas | Jika jalur live berubah, ukur waktu event hingga tampilan, cek perilaku klien lambat, dan pastikan koneksi sumber ditutup saat dibatalkan. |
| Data dan kontrak | Uji upgrade dari skema sebelumnya, retensi, dan kompatibilitas kontrak yang berubah. |

Jika implementasi mengambil pola dari repo lain, jelaskan penerapan dan tesnya dalam perubahan. Periksa lisensi dan atribusi ketika memakai kode sumber secara langsung.
