# Desain arsitektur dan antarmuka

**Desain implementasi · v1.1 · Standalone realtime**

Antarmuka mengikuti alur operator **temukan dampak → periksa bukti → ambil tindakan**. Setiap judul, grafik, kolom, indikator, dan kontrol perlu membantu salah satu langkah tersebut. Lihat [SPEC.md](../spec/SPEC.md) untuk kontrak produk dan syarat penerimaan.

## 1. Arsitektur

```mermaid
flowchart TD
    Host["Metrik host"] --> Collect["Kolektor, event proses, health check"]
    Workloads["Docker, systemd, HTTP"] --> Collect
    Workloads --> Logs["Pembaca histori log dan Live Tail"]

    subgraph App["Satu proses Rust per VPS"]
        Collect -->|Sampel dan event baru| Web["Axum · REST, SSE, aset UI"]
        Collect -->|Histori dan transisi| DB[("SQLite lokal")]
        DB --> Web
        Logs --> Web
    end

    Web --> Browser["Dashboard operator"]
```

| Keputusan | Alasan dan implikasi |
| --- | --- |
| **Pisahkan live dari histori** | SSE mengirim sampel host per detik dan event yang baru diterima. Buffer berbatas menyiapkan titik terbaru saat grafik live dibuka. SQLite menangani grafik historis dan retensi. Penulisan batch histori tidak menahan grafik live. |
| **SSE untuk pembaruan, REST untuk permintaan** | Aliran utama berasal dari server ke browser. SSE memberi channel tetap untuk status, sampel, dan log live. REST digunakan untuk snapshot, histori, pencarian, dan tindakan yang dipicu operator. WebSocket dipertimbangkan jika perlu pertukaran dua arah pada satu koneksi. [Axum SSE](https://docs.rs/axum/latest/axum/response/sse/) · [EventSource](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events/Using_server-sent_events) |
| **Akses log langsung dari sumber** | Adapter systemd atau Docker melayani kueri dan Live Tail. Ketika Live Tail dibuka, bagikan pembacaan upstream untuk sumber yang sama. Batasi buffer per klien dan lepaskan sumber setelah pelanggan terakhir keluar. |
| **Rust menjalankan runtime server** | Penjadwalan, state, parsing, pencarian, penyimpanan, API, dan penyajian aset dijalankan di Rust. React dan Vite dipakai untuk UI awal yang selaras dengan stack internal. Aset build disertakan dalam binary dengan `rust-embed`. |
| **Hub dan agent setelah standalone** | Pertahankan model scope dan event yang sama. Pada tahap berikutnya, hub menerima live telemetry dari agent lewat stream terautentikasi, menyimpan histori, dan membuka sumber log atas permintaan. |

### Struktur kode Rust

| Lokasi awal | Tanggung jawab |
| --- | --- |
| `src/main.rs` dan `src/lib.rs` | Entry point tipis, parsing CLI, startup tugas, graceful shutdown. `lib` memuat modul yang dipakai unit test. |
| `src/config.rs` | Pembacaan TOML, validasi, katalog layanan/sumber, redaksi URL. Dipakai startup dan `doctor`. |
| `src/model.rs` | Identitas, status, payload API, event, bucket, dan baris histori. |
| `src/metrics.rs` | Kolektor `sysinfo`, perhitungan laju jaringan, dan agregasi bucket 30 detik. |
| `src/checks.rs` | Fungsi transisi status HTTP, probe `reqwest`, dan task penjadwalan. |
| `src/live.rs` | Snapshot bersama, buffer live, `watch`/`broadcast`, dan perhitungan kesegaran. |
| `src/logs.rs` | Adapter journald dan Docker Engine, parser, cursor, pencarian, dan `LogHub` untuk Live Tail. |
| `src/process.rs` | Status proses Docker lewat event Engine dan systemd lewat zbus. |
| `src/errors.rs` | Kontrak event error, validasi, fingerprint issue, dan token service. |
| `src/alerts.rs` | Pengiriman notifikasi webhook dan Telegram dari antrean berbatas. |
| `src/storage.rs` dan `migrations/` | SQLite WAL, migrasi, antrean tulis berbatas, kueri histori, issue error, token, retensi, dan checkpoint. |
| `src/http.rs` | Autentikasi akses tingkat bind, REST, SSE, batas koneksi/request, error, dan aset UI. |
| `src/doctor.rs` | Diagnosis baca-saja untuk data, Docker, journald, systemd, dan probe HTTP. |
| `web/` | Router, halaman, komponen antarmuka, serta klien API dan SSE. |

Implementasi `v0.1` menyatukan adapter log di `logs.rs` dan adapter proses di `process.rs` agar batas antarmuka tetap kecil. `v0.2` menambahkan jalur push error: aplikasi mengirim event bertoken, hub mengelompokkan menjadi issue, lalu antrean alert mengirim webhook/Telegram tanpa menahan ingest. Ekstrak submodule khusus ketika salah satu file melewati sekitar 800 baris, membutuhkan fixture terpisah, atau memiliki dua konsumen nyata.

Gunakan satu package Cargo dengan Rust edition 2024. Kunci toolchain stable yang dipilih di `rust-toolchain.toml` dan simpan `Cargo.lock`. Mulai dengan file sederhana. Pecah ke subdirektori saat ukuran atau tanggung jawabnya memerlukan itu. Bangun UI pada tahap build, lalu hasilkan binary rilis dengan aset yang tertanam. Axum memberi cache pada aset ber-hash dan melayani fallback SPA hanya untuk navigasi UI.

### Runtime, scheduler, dan realtime

1. **Startup.** Parse konfigurasi bertipe dengan `serde` dan `toml`. Validasi dan indekskan ID ke katalog sumber. Buka SQLite serta jalankan migrasi sebelum menyajikan histori. Setelah siap, jalankan router dan tugas sumber bersama satu `CancellationToken`. Jika sumber opsional putus, laporkan ke state sumber dan lakukan reconnect dengan backoff berbatas.
2. **Sampling.** Pertahankan satu state `sysinfo` untuk host. Refresh bagian yang ditampilkan di dashboard. Gunakan `tokio::time::interval` dengan `MissedTickBehavior::Skip` untuk menghindari susulan tick setelah keterlambatan. Ukur waktu refresh. Pindahkan kerja sistem yang terbukti memblokir executor ke satu worker blocking, dan pertahankan satu sampel aktif. [Interval Tokio](https://docs.rs/tokio/latest/tokio/time/enum.MissedTickBehavior.html) · [sysinfo System](https://docs.rs/sysinfo/latest/sysinfo/struct.System.html)
3. **HTTP.** Pakai satu `reqwest::Client`, kebijakan redirect `none`, verifikasi TLS, dan timeout per probe. Batasi probe paralel dengan `Semaphore`. Jika satu target masih aktif atau kapasitas habis, lewati tick dan catat penundaan tanpa menambah streak gagal. Gunakan fungsi Rust murni untuk transisi status dan uji dengan hasil serta waktu yang diberikan sebagai parameter. [Reqwest ClientBuilder](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html)
4. **State live.** Simpan state terkini dalam `tokio::sync::watch`. Saat sumber memperbarui state, naikkan revisi proses bersama perubahan state. SSE berlangganan sebelum mengambil snapshot. Receiver yang tertinggal dapat melompat ke state terkini. Buat buffer ring kecil per host hanya untuk sampel grafik terbaru. Simpan histori terpisah untuk kejadian yang harus dapat dilihat kembali. [Tokio watch](https://docs.rs/tokio/latest/tokio/sync/watch/)
5. **Log live.** Gunakan `tokio::sync::broadcast` berbatas per sumber yang sedang aktif. Simpan pesan bersama melalui `Arc` jika ada beberapa penerima. Jika receiver mendapatkan `Lagged`, kirim `stream_state` yang menandai celah, lalu lanjutkan dari entri yang masih tersedia. Lepaskan sumber saat pelanggan terakhir keluar. Gunakan histori dari sumber sebagai jalur pencarian setelah reconnect. [Tokio broadcast](https://docs.rs/tokio/latest/tokio/sync/broadcast/)
6. **Shutdown.** Hentikan permintaan dan penjadwalan baru, batalkan SSE serta adapter sumber, lalu habiskan antrean SQLite dalam tenggat shutdown. Tunggu tugas yang dimiliki aplikasi. Subproses journal yang masih aktif dibatalkan dan ditunggu hingga keluar. [Axum graceful shutdown](https://github.com/tokio-rs/axum/blob/main/examples/graceful-shutdown/src/main.rs) · [CancellationToken](https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html)

### SQLite dan batas kapasitas

- Gunakan **tokio-rusqlite dengan fitur `bundled`** untuk SQLite lokal. Gunakan SQLite yang sudah memuat perbaikan WAL-Reset, versi 3.51.3 atau lebih baru, atau backport resmi yang setara. Buka satu koneksi penulis dan satu pembaca. Aktifkan WAL di disk lokal, tetapkan `busy_timeout` awal 2 detik, dan perbarui skema melalui migrasi SQL berurutan dengan `user_version`. Jalankan migrasi sebelum membuka jalur baca. [Manifest tokio-rusqlite](https://docs.rs/crate/tokio-rusqlite/latest/source/Cargo.toml) · [SQLite WAL](https://sqlite.org/wal.html)
- Tabel awal `metric_buckets`, `check_results`, dan `status_transitions`. Kunci unik bucket adalah host, metrik, seri, dan awal bucket. Seri membedakan mount atau interface. Indeks histori check berdasarkan target dan waktu, serta transisi berdasarkan scope dan waktu. Scope diambil dari katalog tervalidasi. Konsolidasikan penulisan batch dan penghapusan retensi di jalur penulis yang sama.
- Gunakan `mpsc` bounded untuk pengajuan tulis. Jika kapasitas habis, jangan blokir pengiriman live. Tandai histori terganggu melalui `stream_state`, catat jumlah penulisan yang terlewat, dan lanjutkan ketika database pulih. Batasi permintaan baca sebelum masuk ke thread SQLite. Gunakan kueri berparameter, paginasi, backup melalui SQLite Backup API, dan tes restore. [SQLite Backup API](https://sqlite.org/backup.html)

| Setelan awal | Nilai | Alasan |
| --- | --- | --- |
| Probe HTTP bersamaan | 8 per host | Membatasi koneksi keluar dan beban layanan target. |
| Buffer metrik live | Hingga 300 sampel per host | Menyediakan grafik pembuka 5 menit pada interval satu detik. |
| Penulisan dan pembacaan histori | Antrean 256 item tulis, maksimal 4 permintaan histori aktif | Menahan lonjakan singkat sambil membatasi kerja yang boleh menunggu. |
| SSE dan Live Tail | Maksimal 16 SSE aktif per host. Buffer broadcast awal 256 entri per sumber aktif. | Membatasi koneksi dan memori. Penerima lambat menerima penanda celah. |
| Pencarian log | 100 hasil per halaman. Batasi satu scan pada 5 detik atau 10.000 entri, mana yang tercapai dulu. | Menjaga latensi dan membuat hasil parsial bisa dijelaskan. |
| Panjang pesan log | Hingga 16 KiB per pesan yang dipublikasikan. Tandai jika dipotong. | Menjaga ukuran event dan keterbacaan. Terapkan batas sedini yang didukung adapter dan uji pemakaian memori untuk entri berukuran besar. |

Ini setelan awal untuk uji di VPS target. Naikkan kapasitas atau ubah cara kerja setelah melihat hasil ukur, termasuk jumlah koneksi aktif, log yang terlewat, waktu kueri, dan lag database.

Anggaran sumber daya rilis ada di [SPEC §9](../spec/SPEC.md#9-anggaran-lightweight-dan-performa). Tabel di atas mengatur kapasitas operasional; perubahan anggaran harus disertai hasil ukur dan entri [CHANGELOG](../CHANGELOG.md).

### Adapter sumber dan bagian yang digunakan ulang

- **Journald.** Jalankan `journalctl` dengan argumen terstruktur dari katalog. Gunakan output JSON, batas waktu pencarian, dan mode follow hanya saat diperlukan. Tangani cursor, log teks dan byte, input yang rusak, serta proses yang berhenti. zbus menangani subscription dan snapshot status unit melalui D-Bus. [journalctl](https://www.freedesktop.org/software/systemd/man/latest/journalctl.html) · [API systemd](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html)
- **Docker.** Bollard menangani stream log dan event. Adapter memilih container yang terdaftar berdasarkan nama atau gabungan label bawaan `com.docker.compose.project` dan `com.docker.compose.service`. Katalog memetakan hasil ke `source_id` yang stabil dan ID instance aktual. Sinkronkan saat startup, setelah reconnect, dan saat event lifecycle mengubah instance yang cocok. Filter selalu mengikuti selector yang terdaftar. Lanjutkan log dari timestamp sejauh sumber mendukung. [Bollard Docker](https://docs.rs/bollard/latest/bollard/struct.Docker.html) · [Label Compose](https://compose-spec.github.io/compose-spec/container_spec.html)
- **Bagian bersama.** Gunakan satu tipe scope dan katalog sumber, satu fungsi transisi HTTP, satu bentuk `LogEntry`, satu filter kata kunci dan level, serta satu encoder SSE. Gunakan `enum` untuk memilih adapter log. Pembaca sumber menangani perbedaan cursor. Pertahankan satu klien REST dan SSE serta satu formatter waktu di frontend.
- **Batas pengembangan.** Versi pertama merakit modul konkret dalam satu proses. Saat fase hub dan agent dimulai, gunakan ulang kolektor, pemetaan sumber, normalisasi log, dan kontrak event yang sudah teruji. Ekstraksi crate bersama atau transport baru dilakukan saat ada konsumen kedua yang memerlukannya.

### Onboarding operator dan integrasi aplikasi

| Jalur | Implementasi awal | Alasan |
| --- | --- | --- |
| **URL check atau log saja** | `ServiceConfig` memiliki check opsional dan daftar sumber. Validasi minimal satu sumber per layanan. Katalog mengisi nilai bawaan dari scope yang stabil dan menentukan kemampuan yang tampil. | Operator bisa mulai dari `project_id`, `service_id`, dan URL. Worker dapat didaftarkan lewat log serta event proses. |
| **Docker Compose** | Tambahkan varian selector Compose pada adapter Docker yang sama. Pertahankan satu instance aktif per Live Tail dan tampilkan pemilih instance saat ada beberapa replika. Untuk journal, gunakan unit atau container yang tercatat. | Service Compose tetap terhubung saat nama atau ID container berubah, tanpa menambah label aplikasi khusus. |
| **`doctor`** | Entry point menjalankan mode diagnosis sebelum membangun runtime pemantauan. Gunakan loader dan validasi yang sama, lalu cek konfigurasi inti dan kemampuan tiap adapter yang dipilih. Beri satu hasil ringkas per layanan dengan tindakan berikutnya. | Operator bisa memeriksa konfigurasi sebelum restart monitoring. Hasil per layanan membantu menemukan sumber bermasalah ketika project lain sudah bekerja. |
| **Event aplikasi, tahap 2** | Satu kontrak HTTP JSON dengan token per service. Scope berasal dari kredensial. Simpan dan validasi event pada Axum yang sama. Publikasikan issue setelah commit. | HTTP client bawaan aplikasi cukup untuk integrasi awal, dan mekanisme retry dapat diuji lewat `event_id` yang stabil. |

Sertakan satu contoh TOML dan satu unit systemd saat paket standalone dibuat. Di layar **Layanan**, tampilkan **Lihat log** bila ada sumber log yang terdaftar. Bila sumber terdaftar gagal, pertahankan tindakan untuk melihat detail kendala. Untuk layanan yang baru punya URL, letakkan status **Sumber log belum dikonfigurasi** di detail layanan. Tata letak ini memberi tindakan saat tersedia dan menjelaskan kemampuan dari konfigurasi aktif.

## 2. Sistem layout dan navigasi

| Bagian | Desktop | Layar sempit | Fungsi dan alasan posisi |
| --- | --- | --- | --- |
| **Navigasi utama** | Sidebar kiri dengan **Ringkasan**, **Layanan**, **Logs**, lalu **Errors** saat fase itu tersedia. | Navigasi berlabel di bagian atas, di bawah judul aplikasi. | Memperjelas posisi dan memberi akses langsung ke tiga tugas utama. Urutannya mengikuti investigasi. |
| **Judul halaman** | Awal area konten, satu judul per halaman. | Tetap di awal konten. | Membantu orientasi, termasuk saat membuka tautan langsung. |
| **Scope project, environment, host** | Tepat di bawah judul. Scope aktif tampil sebelum grafik atau tabel. | Tetap menampilkan scope aktif. Pindahkan opsi yang jarang dipakai ke kontrol **Filter** jika ruang terbatas. | Mencegah pembacaan data dari host atau lingkungan yang salah. Jika hanya ada satu pilihan, tampilkan sebagai label. |
| **Rentang waktu, zona waktu, kesegaran** | Setelah scope. Tempatkan status koneksi dan waktu data terakhir di ujung baris yang sama jika muat. | Tampilkan rentang, status, dan waktu data terakhir dalam dua baris ringkas. | Waktu kejadian dan kondisi koneksi terlihat sebelum operator menafsirkan data. |
| **Konten utama** | Area fleksibel. Gunakan dua kolom grafik saat label dan garis masih terbaca. | Susun satu kolom. Ringkaskan tabel menjadi baris bertumpuk yang tetap menampilkan tindakan utama. | Mempertahankan urutan baca dan akses ke tindakan pada ukuran layar berbeda. |

**Grid awal untuk prototipe.** Gunakan 12 kolom sejak 1200 px, 8 kolom dari 768–1199 px, dan 4 kolom di bawah 768 px. Grafik memakai 6, 4, dan 4 kolom. Ubah breakpoint mengikuti keterbacaan judul, satuan, dan kontrol saat diuji. Pertahankan urutan DOM sesuai urutan visual. Usulkan jarak 8, 12, 16, dan 24 px agar kontrol yang saling terkait terlihat sebagai satu kelompok.

**Keterbacaan.** Pakai font sistem untuk antarmuka dan monospace untuk log, ID, serta stack trace. Gunakan angka dengan lebar tetap untuk durasi dan timestamp bila tersedia. Gunakan latar netral, garis pemisah seperlunya, dan status dengan label serta ikon. Pakai merah untuk **Down**, warna peringatan untuk anomali yang masih menunggu konfirmasi, dan label netral untuk **Tidak diketahui** atau data yang tidak tersedia. Fokus keyboard perlu terlihat di semua keadaan tersebut.

## 3. Layout per halaman

### Ringkasan

Pertanyaan utama adalah **layanan mana yang perlu saya periksa sekarang?**

| Urutan | Komponen | Penempatan dan alasan |
| --- | --- | --- |
| **1** | **Perlu perhatian** | Di bawah scope, selebar konten. Tampilkan nama layanan, alasan, waktu kejadian, dan aksi **Lihat log**. Saat kondisi normal, gunakan pesan ringkas. Gangguan aktif mendapat ruang sebelum grafik sumber daya. |
| **2** | **Grafik CPU, RAM, disk, jaringan** | Dua grafik per baris pada layar lebar. Pakai sumbu waktu yang selaras dan satuan pada judul atau sumbu. Tampilkan nilai terbaru di dekat grafik agar angka dan trennya dibaca bersama. |
| **3** | **Pemilihan waktu kejadian** | Pada grafik atau rentang waktu bersama. Jika operator memilih periode historis, kunci waktu mulai dan akhir. Poin baru tetap berada di sesi live, sementara periode historis yang sedang diperiksa mempertahankan posisinya. |

Default usulan untuk grafik **Live** adalah 5 menit terakhir. Preset histori 15 menit, 1 jam, 24 jam, dan 7 hari menjadi titik awal uji. Tampilkan celah untuk interval yang hilang dan ringkasan teks berisi nilai terbaru serta puncak pada rentang yang sedang diperiksa.

### Layanan

Pertanyaan utama adalah **apa yang gagal dan bagaimana saya memeriksanya?**

| Blok | Penempatan dan alasan |
| --- | --- |
| **Daftar layanan** | Nama layanan dan status di kolom pertama. Di sebelahnya tampilkan **HTTP**, **Proses**, **Latensi**, dan **Terakhir dicek** sesuai sumber yang tersedia. Tempatkan **Lihat log** pada baris yang sama. Pada mobile tampilkan nama, status, alasan terbaru, dan tindakan sebelum detail tambahan. |
| **Detail layanan** | Saat nama dipilih, buka detail di halaman yang sama atau rute detail dengan scope tetap. Letakkan status HTTP dan status proses berdampingan, lalu riwayat di bawahnya. Operator dapat memahami situasi seperti `HTTP Up` saat satu replika berhenti. |
| **Riwayat kejadian** | Di bawah status terkini, urutkan dari waktu terbaru. Setiap transisi menampilkan alasan dan waktu observasi. **Lihat log** dari riwayat membawa rentang kejadian ke halaman Logs. |

Urutkan gangguan aktif di atas saat halaman dibuka. Pertahankan baris yang sedang difokuskan atau dibaca selama pembaruan live. Beri indikator perubahan status dan cara memuat urutan terbaru ketika diperlukan.

### Logs

Pertanyaan utama adalah **baris mana yang membantu menjelaskan kejadian?**

| Blok | Penempatan dan alasan |
| --- | --- |
| **Scope dan mode** | Pilih service dan sumber di bagian atas hasil, lalu **Riwayat** atau **Live Tail**. Tampilkan rentang waktu di mode Riwayat. Perubahan mode menjadi tindakan yang eksplisit agar operator paham apakah daftar akan terus bergerak. |
| **Filter** | Kata kunci, level jika tersedia, dan indikator cakupan berada tepat di atas hasil. Beri cara menghapus filter yang menyebabkan hasil kosong. |
| **Kontrol Live Tail** | Letakkan **Jeda**, **Lanjutkan**, dan **Ke log terbaru** di dekat daftar. Jika operator menggulir ke atas atau memilih entri, tahan posisi baca. Tampilkan jumlah baris baru jika dapat dihitung. |
| **Daftar log** | Tampilkan waktu, level, service atau instance, dan isi pesan. Prioritaskan isi pesan di viewport sempit. Gunakan urutan terbaru dulu untuk histori dan kronologis ke bawah untuk Live Tail. Posisikan keterangan urutan dekat daftar. |
| **Detail entri** | Buka panel samping pada layar besar atau dialog layar penuh pada mobile. Tampilkan pesan utuh, metadata sumber, dan stack trace bila tersedia. Saat ditutup, kembalikan fokus ke entri yang membuka detail. |

### Errors · tahap 2

Daftar issue menempatkan jenis error, service, jumlah kejadian, dan waktu terakhir di baris yang sama. Detail memuat stack trace, rilis, serta tautan **Lihat log terkait**. Penempatan tersebut membantu operator memilih issue yang perlu ditangani sebelum membaca rincian tiap kejadian.

## 4. Interaksi, status, dan aksesibilitas

| Keadaan | Yang ditampilkan | Tindakan operator |
| --- | --- | --- |
| **Live** | Label koneksi dan waktu data terakhir. | Lihat perubahan tanpa refresh. |
| **Menyambung ulang** | Data terakhir tetap terlihat dengan penanda koneksi. | Baca data terakhir atau tunggu penyambungan. |
| **Data kedaluwarsa** | Waktu terakhir dan nama sumber yang terlambat. | Periksa sumber atau host yang ditandai. |
| **Memuat** | Placeholder mengikuti ukuran komponen dan teks status untuk pembaca layar. | Lanjutkan setelah data muncul. |
| **Tidak ada hasil** | Filter atau rentang yang dipakai ditampilkan. | Ubah rentang atau hapus filter. |
| **Sumber tidak tersedia** | Tampilkan sumber yang gagal diakses dengan pesan operasional yang aman. | Pindah sumber atau coba lagi. |
| **Hasil parsial** | Jelaskan bahwa batas scan atau celah stream tercapai. | Persempit rentang, lanjutkan jika ada cursor, atau buka riwayat sumber. |

- Pertahankan project, environment, host, service, dan rentang absolut yang relevan saat membuka tautan atau kembali ke halaman sebelumnya. Simpan kata kunci log di state tampilan dan kirim lewat body pencarian.
- Gunakan label status yang bisa dibaca tanpa warna. Targetkan WCAG 2.2 AA. Utamakan fokus yang terlihat, urutan keyboard yang logis, reflow, kontras, dan pesan status yang diumumkan sesuai kebutuhan. Hindari pengumuman otomatis untuk setiap sampel dan setiap baris log agar operator dapat mengikuti konteks. [WCAG 2.2](https://www.w3.org/TR/WCAG22/)
- Sediakan ringkasan teks dan satuan untuk grafik. Informasi yang muncul di tooltip tetap dapat diakses tanpa hover. Tombol tindakan yang sering disentuh mempunyai ruang yang cukup. Target sentuh 44 px adalah usulan desain untuk kontrol utama pada mobile.
- Uji alur **gangguan → Lihat log → temukan entri → kembali** dengan keyboard dan sentuhan. Minta operator menjelaskan arti status HTTP, status proses, dan status koneksi live dari tampilan. Jika tertukar, perbaiki label atau posisi sebelum mematangkan tampilan.

## 5. Stack dan rujukan implementasi

| Area | Pilihan untuk proyek | Source yang layak diperiksa |
| --- | --- | --- |
| Server dan SSE | **Axum, Tokio, tokio-util, tower-http** untuk lifecycle, pembatasan request, dan pengiriman pembaruan. | Contoh resmi [Axum graceful shutdown](https://github.com/tokio-rs/axum/blob/main/examples/graceful-shutdown/src/main.rs), [static file server](https://github.com/tokio-rs/axum/blob/main/examples/static-file-server/src/main.rs), dan [SSE](https://docs.rs/axum/latest/axum/response/sse/). |
| Konfigurasi dan diagnosis | **Serde, serde_json, toml** untuk kontrak data. **tracing** dan **tracing-subscriber** untuk log operasional dengan ID sumber, durasi, dan kategori error. | [Serde](https://serde.rs/) dan [tracing-subscriber](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/). |
| Metrik Linux | **sysinfo** dengan refresh selektif dan satuan yang didefinisikan. | [Dependensi bottom](https://github.com/ClementTsang/bottom/blob/main/Cargo.toml), [kolektor CPU Node Exporter](https://github.com/prometheus/node_exporter/blob/master/collector/cpu_linux.go), dan [kolektor `/proc` Netdata](https://github.com/netdata/netdata/blob/master/src/collectors/proc.plugin/README.md). |
| Probe HTTP | **reqwest** untuk client bersama dengan timeout dan batas paralel. | [Registry client Astral uv](https://github.com/astral-sh/uv/blob/main/crates/uv-client/src/registry_client.rs) dan [model monitor Uptime Kuma](https://github.com/louislam/uptime-kuma/blob/master/server/model/monitor.js) untuk pola state check. |
| Logs dan lifecycle | **Bollard**, **journalctl**, dan **zbus** sesuai sumber. | [Manifest Vector](https://github.com/vectordotdev/vector/blob/master/Cargo.toml), [struktur entri Dozzle](https://github.com/amir20/dozzle/blob/main/internal/container/types.go), [API D-Bus systemd](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html), dan [zbus](https://docs.rs/zbus/latest/zbus/). |
| Penyimpanan | **SQLite + tokio-rusqlite** untuk transaksi dan akses di thread latar belakang. | [Desain tokio-rusqlite](https://docs.rs/tokio-rusqlite/latest/tokio_rusqlite/) dan [SQLite Backup API](https://sqlite.org/backup.html). |
| UI, grafik, dan aset | **React, TypeScript, TanStack Router, Vite, uPlot, rust-embed**. | [Manifest Grafana UI](https://github.com/grafana/grafana/blob/main/packages/grafana-ui/package.json), [Grafana LogsTable](https://github.com/grafana/grafana/blob/main/public/app/features/explore/Logs/LogsTable.tsx), [build statis Vite](https://vite.dev/guide/static-deploy.html), dan [rust-embed](https://docs.rs/rust-embed/latest/rust_embed/). |
| Error dan lintas VPS | Event terstruktur di Rust dan pola hub–agent untuk tahap lanjutan. | [Sentry Rust dan tracing](https://docs.rs/crate/sentry-tracing/latest/source/README.md), [OpenTelemetry context propagation](https://opentelemetry.io/docs/concepts/context-propagation/), dan [source agent Beszel](https://github.com/henrygd/beszel/blob/main/agent/system.go). |

Jika porsi kode UI berbahasa Rust perlu ditambah, evaluasi **Leptos CSR + Trunk** pada satu prototipe dengan grafik, rentang waktu, dan Logs. Gunakan API Axum yang sama dan bandingkan ukuran aset, waktu interaktif, integrasi grafik, serta pengalaman keyboard. [Leptos CSR](https://book.leptos.dev/deployment/csr.html)
