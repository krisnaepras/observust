# Spesifikasi produk dan teknis

**Rencana implementasi · v1.1 · Standalone realtime**

Dokumen ini menetapkan perilaku yang harus dibuktikan saat implementasi. Arsitektur, rujukan source code, dan alasan penempatan komponen ada di [DESIGN.md](../design/DESIGN.md).

## 1. Tujuan dan cakupan

Operator internal pada satu VPS Linux dapat mengidentifikasi layanan yang bermasalah, melihat perubahan status dan kondisi host secara live, serta membuka log terkait dari satu dashboard. Satu instalasi mencakup banyak project, service, dan instance yang dikonfigurasi.

| Tahap | Cakupan |
| --- | --- |
| **1 · Standalone** | Metrik host, status proses Docker atau systemd, health check HTTP, histori SQLite, dan pencarian log serta Live Tail dari sumber yang terdaftar. Axum menyajikan UI dan API. |
| **2 · Errors** | Penerimaan event error aplikasi, deduplikasi kiriman, pengelompokan issue, stack trace dan versi rilis bila dikirim, serta tautan ke log yang berkorelasi. |
| **3 · Hub dan agent** | Satu UI pusat. Satu agent per VPS untuk metrik, status, dan pembacaan log lokal. Telemetri live dan pengiriman histori memiliki jalur terpisah. |
| **Backlog** | Notifikasi, statistik resource per container, dan kebutuhan kompatibilitas dengan protokol ingest pihak ketiga. |

## 2. Identitas, konfigurasi, dan akses

- Gunakan `project_id`, `environment`, `service_id`, dan `host_id` sebagai cakupan data. `instance_id` digunakan jika sumber dapat dibedakan per replika. `target_id` mengidentifikasi health check dan `source_id` mengidentifikasi sumber log. Nama tampilan dan nama container dapat berubah tanpa mengganti identitas histori project dan service.
- Rust membaca TOML dari `MONITOR_CONFIG`, dengan lokasi default `/etc/observust/config.toml` dan listen default `127.0.0.1:61234`. Satu blok `[[services]]` menetapkan identitas layanan. Definisikan check HTTP, satu atau beberapa sumber log, atau keduanya. Validasi ID duplikat dalam cakupannya, pilihan sumber yang saling bertentangan, dan nilai di luar batas saat startup. Konfigurasi diterapkan saat service monitoring dimulai atau direstart.
- Untuk satu service baru, `project_id`, `service_id`, dan konfigurasi minimal satu sumber adalah field wajib. Jika kosong, `name` menggunakan `service_id` dan `environment` menggunakan `default`. Bentuk `target_id` dari scope stabil untuk satu check jika operator tidak menuliskannya. Lakukan hal yang sama untuk satu `source_id` log. Jika ada beberapa sumber log pada satu layanan, masing-masing memerlukan `source_id` eksplisit agar referensi tetap stabil saat diurutkan ulang.
- Target pengecekan HTTP berasal dari konfigurasi admin. REST dan SSE memakai kebijakan akses yang sama. Pada deployment awal, bind ke loopback dan akses melalui SSH, atau melalui reverse proxy tepercaya dengan HTTPS dan autentikasi operator. Sumber yang tersedia tetap dibatasi oleh pemetaan server.
- Konektor Docker Engine diaktifkan bila aksesnya sudah diotorisasi di host. Pilih container dengan nama atau pasangan `compose_project` dan `compose_service`; keduanya memakai adapter Engine yang sama. Untuk container yang sudah memakai driver `journald`, baca log dari journal berdasarkan nama container yang tercatat. Bila sumber event Engine tidak tersedia, tampilkan status proses sebagai **Tidak tersedia** dan terus tampilkan hasil HTTP yang ada. [Otorisasi Docker Engine](https://docs.docker.com/engine/extend/plugins_authorization/) · [Driver journald](https://docs.docker.com/engine/logging/drivers/journald/) · [Label Compose](https://compose-spec.github.io/compose-spec/container_spec.html)

### Cara mendaftarkan project

Rilis standalone menyertakan binary Linux, unit systemd contoh, dan contoh TOML. Operator dapat mendaftarkan project dengan satu blok di TOML pusat. Jalankan `observust doctor` dengan identitas yang akan menjalankan service untuk memeriksa konfigurasi, lokasi data, dan akses sumber yang tercantum. Diagnosis menampilkan layanan yang dapat dihubungkan dan tindakan yang perlu dilakukan bila ada kendala. Rahasia, isi log, dan parameter sensitif pada URL dikeluarkan dari hasil diagnosis.

`doctor` menggunakan konfigurasi dan katalog yang sama dengan runtime. Diagnosis bersifat baca-saja. Gunakan `observust doctor --probe-http` untuk menjalankan satu probe per target yang terkonfigurasi, dengan timeout dan batas paralel runtime. Konfigurasi inti yang tidak valid atau direktori data yang terbukti tidak dapat diakses menggunakan exit code gagal. Target sedang down, sumber log yang belum aktif, atau akses opsional yang belum dapat diverifikasi ditampilkan sebagai peringatan sehingga operator masih bisa memulai monitoring yang tersedia. Untuk sumber yang belum dapat diverifikasi, tampilkan **Belum terverifikasi**.

Contoh di bawah menunjukkan tiga jalur yang bisa dicampur dalam file yang sama. Opsi yang tidak ditulis memakai default dari spesifikasi.

```toml
[server]
listen = "127.0.0.1:61234"

[database]
path = "/var/lib/observust/monitor.db"

[host]
id = "vps-01"

[[services]]
project_id = "website"
service_id = "public"

[services.check]
url = "https://example.com/"

[[services]]
project_id = "crm"
environment = "production"
service_id = "api"
name = "CRM API"

[services.check]
url = "http://127.0.0.1:3000/health"

[[services.logs]]
source_id = "crm-api-log"
kind = "journal"
unit = "crm-api.service"

[[services]]
project_id = "crm"
environment = "production"
service_id = "worker"
name = "CRM Worker"

[[services.logs]]
source_id = "crm-worker-log"
kind = "docker"
compose_project = "crm"
compose_service = "worker"
```

Pada sumber Docker dengan `kind = "docker"`, `container` dapat dipakai sebagai ganti pasangan Compose. Untuk sumber Docker dengan `kind = "journal"`, gunakan `container` sebagai ganti `unit`. Setiap selector menunjuk ke log yang sudah tersedia pada host. Jika satu service Compose memiliki beberapa replika, log ditampilkan per instance dan Live Tail mengikuti satu instance yang dipilih.

## 3. Metrik host, histori, dan status

| Data | Perilaku awal | Keadaan khusus |
| --- | --- | --- |
| **CPU** | Penggunaan host dalam persen, dihitung dari dua sampel berurutan. | Sampel awal sebelum ada baseline ditampilkan sebagai data belum tersedia. |
| **RAM** | Simpan total dan RAM yang tersedia dalam byte. Penggunaan dihitung dari total dikurangi RAM tersedia. | Tampilkan kapasitas dan persentase bersama saat total valid. |
| **Disk** | Tampilkan pemakaian kapasitas per mount yang dipantau. Simpan nilai byte dan label mount. | Mount hilang ditandai tidak tersedia. Mount yang berbeda tidak dijumlahkan tanpa definisi agregasi yang eksplisit. |
| **Jaringan** | Laju masuk dan keluar per interface, dalam byte per detik, dari selisih counter dan durasi aktual. | Counter yang reset menghasilkan celah sampai baseline berikutnya siap. |
| **Status proses** | Pasang pembacaan event Docker atau systemd dan sinkronkan keadaan awal. Teruskan perubahan segera setelah diterima, termasuk instance yang terdampak. | Setelah koneksi sumber pulih, sinkronkan ulang keadaan. Bedakan keadaan proses, ketersediaan sumber, dan hasil HTTP. |
| **Health check HTTP** | Default interval **30 detik**, timeout **3 detik**, dan sukses untuk respons **2xx**. Gunakan GET. Redirect menjadi respons yang dievaluasi secara langsung. Target kritis dapat memakai interval **1 detik** setelah diuji bebannya. Satu check aktif per target. | Dua hasil gagal berturut-turut menandai **Down**. Satu hasil sukses menandai **Up**. Sebelum ada bukti cukup atau data sudah kedaluwarsa, status **Unknown**. Tick yang dilewati tidak dihitung sebagai kegagalan. |

- **Live** menggunakan sampel host setiap **1 detik** saat kolektor sehat. Gunakan timestamp pengukuran untuk menggambar titik dan tampilkan celah pada sampel yang hilang. Kontrol koneksi browser terpisah dari indikator kesegaran data sumber.
- **Histori** menyimpan agregat metrik per bucket **30 detik** dengan jumlah sampel, nilai terakhir, dan puncak yang relevan. Simpan hasil tiap health check serta transisi status secara terpisah. Retensi awal **7 hari** dan dapat diubah. Jalur live tidak menunggu transaksi penulisan histori.
- Gunakan UTC untuk waktu data dan simpan waktu observasi serta penerimaan jika keduanya tersedia. Gunakan pengukuran monotonic untuk durasi. UI menampilkan zona waktu secara eksplisit. Nilai `null` atau data hilang dipertahankan sebagai keadaan tersendiri.
- Pada kegagalan pertama, tampilkan hasil dan alasan terbaru sambil mempertahankan status terakhir yang masih segar. Default kesegaran status HTTP adalah tiga kali interval ditambah timeout. Untuk metrik host, tandai sumber kedaluwarsa jika tiga interval sampling terlewat. Setelah restart, tentukan kesegaran dari timestamp yang tersimpan atau pakai **Unknown**. Jangan hitung periode tanpa observasi sebagai downtime terkonfirmasi.
- Status host yang mati total hanya bisa ditentukan dari titik observasi di luar host setelah batas waktu yang digunakan. Status `health_status` Docker mengikuti jadwal health check dari container. [Event Docker](https://docs.docker.com/reference/cli/docker/system/events/) · [API D-Bus systemd](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html)

## 4. Log dan investigasi

1. Pemetaan sumber berasal dari konfigurasi. Docker memakai `stdout` dan `stderr` yang tersedia lewat Engine atau driver `journald`. Unit systemd dibaca dari journal. Pakai level yang dikirim aplikasi atau metadata sumber. Tampilkan **Level tidak tersedia** jika tidak ada.
2. Pencarian menerima scope, rentang waktu, kata kunci literal, dan level bila tersedia. Tampilkan **100 hasil per halaman** sebagai default. Terapkan paginasi pada hasil yang cocok. Kaitkan cursor dengan sumber, filter, dan urutan yang sama. Jika batas scan tercapai atau sumber tidak dapat melanjutkan secara andal, beri status **Hasil parsial** dan tindakan mempersempit rentang. Tawarkan kelanjutan jika cursor tersedia.
3. **Lihat log** dari gangguan membawa `service_id`, scope aktif, dan rentang awal sekitar kejadian. Jendela usulan adalah **5 menit sebelum dan 5 menit sesudah** waktu kejadian. Operator dapat mengubahnya. Tautan menyimpan waktu absolut agar hasil dapat dibuka kembali.
4. Live Tail hanya aktif untuk satu sumber yang dipilih dalam mode **Live**. Adapter mengirim histori awal terbatas dan baris baru. Gunakan cursor jurnal jika tersedia. Untuk Docker, perlakukan kelanjutan berbasis timestamp sebagai best effort, karena beberapa baris dapat memiliki timestamp sama. Tandai celah yang diketahui atau rentang yang kelengkapannya tidak dapat dipastikan setelah reconnect. Pertahankan posisi baca dan lepaskan upstream saat langganan terakhir berakhir.
5. Retensi log mentah mengikuti Docker atau journal. Bedakan **Tidak ada hasil**, **Data di luar retensi**, **Sumber tidak tersedia**, dan **Hasil parsial** jika backend dapat membedakannya. Bila backend tidak bisa memastikan rentang retensi, tampilkan cakupan histori yang diketahui.

## 5. Kontrak API dan stream v1

Rute berikut adalah baseline implementasi. Versikan bentuk payload dan validasi parameter di server. Snapshot, riwayat, dan stream memakai identitas sumber yang sama.

| Rute | Peran |
| --- | --- |
| `GET /api/v1/snapshot` | Mengambil scope, status terkini, waktu data terakhir, dan sampel live terbaru yang masih ada di buffer. Menjadi baseline saat halaman dibuka atau koneksi live pulih. |
| `GET /api/v1/metrics` | Mengambil seri teragregasi untuk scope, metrik, dan rentang waktu yang diminta dengan batas titik. |
| `GET /api/v1/services/{service_id}/checks` | Mengambil riwayat health check dan transisi status, dengan scope server dan rentang waktu. |
| `POST /api/v1/logs/query` | Pencarian baca-saja dengan filter di body. Respons membawa hasil, cursor lanjutan jika ada, dan informasi cakupan atau hasil parsial. |
| `GET /api/v1/events` | SSE untuk scope aktif. Kirim `snapshot` awal, lalu perubahan. Jika Live Tail dipilih, terima hanya `source_id` yang terdaftar. |
| `GET /api/v1/healthz` | Pemeriksaan hidup proses untuk supervisor. Mengembalikan revisi snapshot dan waktu pembuatan. |
| `POST /api/v1/error-events` | Ingest error aplikasi dengan `Authorization: Bearer`; token mengikat project, environment, dan service. `event_id` dipakai untuk deduplikasi. |
| `GET /api/v1/errors/issues` | Daftar issue error dengan filter scope dan status. |
| `GET /api/v1/errors/issues/{id}` | Detail issue beserta 50 event terbaru, stack trace, release, dan trace/request ID. |
| `POST /api/v1/errors/issues/{id}/resolve` | Tandai issue selesai; event berikutnya membuka kembali issue dan mengirim alert regresi. |

### Bentuk respons v1

- **snapshot** memuat `schema_version`, `revision`, `generated_at`, `host`, `services`, dan `metric_buffer` berisi maksimal 300 sampel. Setiap layanan memuat `check`, `process`, dan `log_sources`; status yang kedaluwarsa membawa `stale: true`.
- **metrics** menerima `metric`, `series`, `from`, `to`, `max_points` dan mengembalikan titik `{ at, value, peak }` yang sudah di-downsample. Nilai waktu adalah epoch detik.
- **checks** mengembalikan hasil check terbaru dan transisi status untuk satu layanan dalam rentang yang diminta.
- **logs/query** mengembalikan `entries`, `next_cursor`, `partial`, `reason`, dan `scanned`. Cursor bersifat opak, terikat pada sumber dan filter, dan halaman default berisi 100 baris. Batas satu pemindaian adalah 5 detik atau 10.000 baris.
- **error-events** menerima `event_id`, `occurred_at`, `error_type`, `message`, serta opsional `stacktrace`, `release`, `trace_id`, `request_id`, `context`, dan `breadcrumbs`. Respons `202` untuk event baru dan `200` untuk duplikat. Token ditolak dengan `401`, rate limit dengan `429`.
- **errors/issues** mengembalikan issue dengan hitungan kejadian, first/last seen, status, dan metadata terakhir.
- Error REST memakai amplop `{ "error": "kode_stabil", "message": "pesan aman" }`. `503` dan `429` menyertakan `Retry-After`.

### Perilaku SSE

- Gunakan satu koneksi untuk scope aktif per tab browser. Server menyiapkan subscription sebelum membangun snapshot pertama. Setelah snapshot, event state membawa revisi monotonik selama proses berjalan. Abaikan revisi yang lebih lama dari snapshot aktif. Untuk histori log, pertahankan aturan cursor per sumber.
- Jenis event `snapshot`, `metric_sample`, `service_state`, `log_line`, dan `stream_state`. `service_state` membawa status proses dan HTTP sebagai bagian yang berbeda. Gunakan `schema_version`, timestamp UTC, scope yang relevan, dan `data` bertipe. Snapshot baru menjadi baseline pada reconnect, termasuk setelah restart. [Axum SSE](https://docs.rs/axum/latest/axum/response/sse/) · [EventSource](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events/Using_server-sent_events)
- Saat klien tertinggal, prioritaskan status dan sampel terbaru. Batasi buffer log dan beri penanda jika ada baris yang terlewat. Ketika stream putus, pertahankan data terakhir dengan indikator, muat ulang snapshot saat terhubung, lalu lanjutkan Live Tail sesuai kemampuan sumber.
- Gunakan keepalive, kontrol buffering di proxy, dan batas koneksi global yang dapat dikonfigurasi. Batalkan koneksi lama saat scope berganti. Untuk REST gunakan kode error stabil dan pesan yang aman, termasuk `503` dengan `Retry-After` saat kapasitas operasi terbatas. SSE yang sudah terkirim memakai `stream_state` untuk melaporkan gangguan pada sumber.

## 6. Kontrak untuk tahap lanjutan

Ingest error, token per service, grouping issue, dan notifikasi sudah tersedia pada `v0.2.0`. Korelasi trace otomatis, SDK bahasa, dan hub–agent masih tahap lanjutan.

- **Errors.** Gunakan `POST /api/v1/error-events` dengan JSON dan `Authorization: Bearer …` melalui HTTPS. Token server mengikat project, environment, dan service. Field minimum `event_id`, `occurred_at` dalam UTC, `error_type`, dan `message`. Simpan `stacktrace`, `release`, `trace_id`, atau `request_id` bila dikirim. Akui event setelah commit, lalu perbarui UI. Deduplicasi kiriman ulang per scope dan kelompokkan issue dengan fingerprint stabil berbasis service, tipe error, dan frame aplikasi yang relevan atau kode error stabil. Kirim melalui jalur error reporting yang terpisah dari request utama dan gunakan timeout terbatas.
- **Korelasi.** Gunakan `traceparent` pada HTTP dan metadata yang sesuai di antrean. Korelasi membutuhkan setiap service mencatat `trace_id` yang diteruskan. Error browser dikirim dari instrumentasi frontend. [OpenTelemetry Context Propagation](https://opentelemetry.io/docs/concepts/context-propagation/)
- **Hub dan agent.** Gunakan satu binary untuk mode `standalone`, `hub`, dan `agent`. Hub membuka stream terautentikasi ke agent melalui jaringan privat. Kiriman histori menggunakan batch dengan ID stabil, retry terbatas, dan buffer lokal berbatas. Hub mengakui batch setelah commit. Ketika agent offline, histori yang sudah diterima tetap bisa dibaca, sedangkan sumber live ditandai terputus.

Contoh permintaan tahap 2. Saat fitur diimplementasikan, ganti URL, timestamp, dan ID sesuai kejadian. Pertahankan ID yang sama jika mengirim ulang event yang sama.

```bash
curl --fail-with-body --max-time 3 \
  -H "Authorization: Bearer ${MONITORING_ERROR_TOKEN}" \
  -H 'Content-Type: application/json' \
  --data '{"event_id":"evt-example-001","occurred_at":"2026-12-01T07:00:00Z","error_type":"DatabaseTimeout","message":"Operasi penyimpanan melewati batas waktu"}' \
  https://monitoring.example.com/api/v1/error-events
```

## 7. Urutan pengerjaan versi pertama

| Langkah | Hasil yang dapat diperiksa |
| --- | --- |
| **1. Host live** | Package Cargo, konfigurasi tervalidasi dan `doctor`, Axum melayani UI, dan grafik host menampilkan `snapshot` serta update SSE. Uji pembaruan, refresh, putus koneksi, dan shutdown. |
| **2. Health check dan histori** | Integrasikan HTTP, status layanan, SQLite, migrasi, dan retensi. Uji transisi status sebagai fungsi domain dan persistensi melalui restart. |
| **3. Log dan event proses** | Implementasikan journald sebagai adapter pertama, lalu Bollard dengan selector nama container serta pasangan Compose. Tambahkan lifecycle systemd lewat zbus dan event Docker bila akses tersedia. Uji riwayat, Live Tail, paginasi yang didukung, redeploy Compose, dan alur **Lihat log**. |
| **4. Uji rilis di Linux** | Jalankan alur operator, uji desktop dan mobile, verifikasi akses, reconnect, konkurensi, dan retensi. Catat latensi serta pemakaian resource dengan konfigurasi dan data uji yang dapat diulang. |

## 8. Kriteria penerimaan versi pertama

| Pemeriksaan | Bukti penerimaan |
| --- | --- |
| **Deployment** | Satu service monitoring pada VPS target menyajikan dashboard dan API yang dapat diakses melalui jalur yang dikonfigurasi. Setelah restart, konfigurasi, scope, dan riwayat tetap ada. |
| **Integrasi project** | Dari satu instalasi, daftarkan URL eksternal, unit systemd, dan service Compose dengan blok konfigurasi. Jalankan `doctor` untuk akses berhasil dan gagal, lalu restart monitoring saja. Redeploy container Compose dan verifikasi service tetap terpetakan, instance baru muncul, dan kondisi pertama yang belum terverifikasi diberi label yang benar. |
| **Realtime** | Dashboard terbuka menerima grafik per detik, status proses, hasil check, dan Live Tail tanpa reload. Target **p95 ≤ 1 detik** dari sampel siap atau event diterima proses monitoring hingga terlihat di browser pada skenario uji target. Ukur waktu deteksi sumber secara terpisah. |
| **Status dan kegagalan** | Simulasikan kegagalan HTTP pertama dan kedua, pemulihan, satu proses Docker atau systemd berhenti, sumber putus, dan data kedaluwarsa. UI menjelaskan status dan waktu observasi tanpa mencampur status proses dan HTTP. |
| **Pencarian dan Live Tail** | Temukan hasil di luar 100 baris terbaru. Uji hasil parsial, sumber tidak tersedia, retensi, perubahan filter, jeda, dan penyambungan ulang. Verifikasi pembacaan upstream ditutup ketika tidak dipakai. |
| **Isolasi dan beban** | Sumber di luar scope ditolak. Uji log ramai, klien lambat, antrean penuh, dan restart. Catat RAM, CPU, disk, serta respons pada dashboard tertutup, grafik 7 hari, pencarian histori, dan Live Tail. Mulai dari satu dan lima tab pada VPS target. Catat jumlah service, laju log, dan konfigurasi mesin agar hasil dapat diulang. Bandingkan hasil dengan anggaran [§9](#9-anggaran-lightweight-dan-performa). |
| **UI/UX** | Jalankan skenario **gangguan → Lihat log → temukan baris terkait** di desktop dan mobile, termasuk keyboard. Verifikasi status live, empty state, dan fokus yang tidak berpindah karena data baru. |

Nilai awal seperti timeout, jendela log ±5 menit, dan batas kapasitas di [DESIGN.md](../design/DESIGN.md) dapat dituning dari bukti uji. Buktikan target latensi dan seluruh anggaran [§9](#9-anggaran-lightweight-dan-performa) sebelum menyatakan versi pertama siap rilis.

## 9. Anggaran lightweight dan performa

Angka berikut adalah anggaran rilis, bukan hasil ukur. Semuanya dibuktikan pada workload rujukan di M4. Perubahan anggaran hanya dilakukan dengan hasil ukur baru dan dicatat di [CHANGELOG](../CHANGELOG.md).

**Workload rujukan:** VPS 2 vCPU, 2 GiB RAM, disk lokal; 20 service (10 health check interval 30 detik dan 10 sumber log); laju 100 baris log per detik saat Live Tail; retensi 7 hari; satu tab untuk pengukuran latensi dan lima tab untuk uji batas memori.

| Area | Anggaran awal | Bukti |
| --- | --- | --- |
| Binary rilis | ≤ 25 MB dengan aset UI tertanam | `ls -lh target/release/observust` |
| RSS saat idle | ≤ 64 MiB setelah 5 menit dengan dashboard tertutup | `VmRSS` di `/proc/<pid>/status` |
| RSS dengan 5 tab dan Live Tail | ≤ 128 MiB | pengukuran yang sama |
| CPU | ≤ 2% satu core rata-rata 5 menit dengan dashboard tertutup | `pidstat -p <pid> 1 300` |
| Startup | ≤ 2 detik dari proses mulai sampai snapshot siap | timestamp log |
| Latensi realtime | p95 ≤ 1 detik, sesuai [§8](#8-kriteria-penerimaan-versi-pertama) | timestamp sumber dan browser |
| Bundle UI awal | ≤ 250 KB gzip untuk route pertama | laporan build Vite |
| Disk histori | ≤ 500 MB untuk 7 hari | ukuran database setelah uji retensi |

Anggaran ini mengikat implementasi: tanpa database eksternal, tanpa buffer tak terbatas, dan tanpa polling yang lebih rapat dari interval yang dibutuhkan. Jika satu fitur melewati anggaran, ukur penyebabnya sebelum menaikkan angka.

### Hasil ukur lokal

Diukur pada 2026-12-02 di WSL2 Kali (12 vCPU, 7,6 GiB RAM) dengan satu layanan dan fixture log. Ini bukti awal, bukan pengganti uji VPS target.

| Area | Hasil | Anggaran |
| --- | --- | --- |
| Binary rilis | 15 MB | ≤ 25 MB |
| RSS idle | 14,6 MiB | ≤ 64 MiB |
| RSS 5 koneksi SSE | 10,7–14,6 MiB | ≤ 128 MiB |
| CPU | 0,1–0,3% satu core | ≤ 2% |
| Startup sampai `healthz` | 70 ms | ≤ 2 detik |
| Bundle UI | 125 KB gzip | ≤ 250 KB gzip |
| SQLite | 3.54.1 | ≥ 3.51.3 |

p95 latensi realtime, RSS pada beban penuh, dan pertumbuhan disk 7 hari masih menunggu pengukuran VPS target.
