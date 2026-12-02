# Dokumentasi Observust

Indeks dokumen. Tujuan produk dan cara memulai ada di [README](../README.md); aturan kerja agen dan kontributor ada di [AGENTS](../AGENTS.md).

## Baca sesuai kebutuhan

| Dokumen | Isi | Dibaca saat |
| --- | --- | --- |
| [install.md](install.md) | Cara memasang, upgrade, dan uninstall service. | Saat menyiapkan host atau rilis. |
| [errors.md](errors.md) | Ingest error, token service, grouping issue, dan notifikasi. | Saat menghubungkan backend atau mengatur alert. |
| [spec/SPEC.md](spec/SPEC.md) | Perilaku produk, kontrak data dan API, kriteria penerimaan. | Menentukan cakupan atau mengubah kontrak. |
| [design/DESIGN.md](design/DESIGN.md) | Arsitektur Rust, adapter sumber, kapasitas, layout dan interaksi UI. | Merancang implementasi atau tampilan. |
| [decisions/README.md](decisions/README.md) | Keputusan arsitektur yang diterima, status, dan riwayat penggantiannya. | Saat mempertanyakan atau mengganti keputusan. |
| [TODO.md](TODO.md) | Status pekerjaan aktif dan langkah berikutnya. | Memulai, memblokir, atau menyelesaikan pekerjaan. |
| [CHANGELOG.md](CHANGELOG.md) | Riwayat perubahan yang terlihat operator atau kontributor. | Sebelum commit atau rilis. |

Urutan baca untuk kontributor baru: [README](../README.md) → [SPEC](spec/SPEC.md) → [DESIGN](design/DESIGN.md) → [TODO](TODO.md).

## Aturan dokumentasi

1. **Satu sumber kebenaran.** Kontrak produk dan API hanya di SPEC; arsitektur dan alur UI hanya di DESIGN. Tautkan, jangan salin isinya.
2. **Selalu diperbarui.** Setiap pekerjaan yang selesai mencentang item di [TODO.md](TODO.md) dan menambah entri `[Unreleased]` di [CHANGELOG.md](CHANGELOG.md).
3. **Perubahan menyentuh dokumen yang tepat.** Perubahan kontrak memperbarui SPEC; perubahan arsitektur, integrasi, atau layout memperbarui DESIGN; perubahan cakupan memperbarui keduanya bersama TODO.
4. **Tulisan ringkas.** Kalimat pendek, tabel untuk perbandingan, tautan ke sumber asli. Tulis dalam bahasa Indonesia; pertahankan istilah teknis, nama field, dan kode dalam bahasa Inggris.
5. **TODO bukan arsip.** TODO hanya memuat pekerjaan yang belum selesai atau baru selesai. Riwayat lengkap ada di CHANGELOG.

## Keputusan arsitektur

Keputusan yang sulit dibalik dan memengaruhi lebih dari satu modul dicatat sebagai [ADR](decisions/README.md). Detail implementasi tetap di DESIGN; ADR menyimpan status dan riwayat penggantian. Jangan mengubah ADR yang sudah diterima; buat pengganti dengan nomor baru.
