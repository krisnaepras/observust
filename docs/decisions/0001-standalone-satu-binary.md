# 0001 · Standalone satu binary per VPS

- Status: Diterima
- Tanggal: 2026-12-01
- Cakupan: rilis v1.1
- Rujukan: [SPEC §1](../spec/SPEC.md#1-tujuan-dan-cakupan) · [DESIGN §1](../design/DESIGN.md#1-arsitektur)

## Konteks

Operator internal mengelola beberapa aplikasi pada satu VPS. Mengirim data ke hub pusat sejak awal menambah komponen jaringan, autentikasi, dan penyimpanan sebelum ada konsumen kedua. Dashboard harus tetap berfungsi ketika jaringan pusat bermasalah.

## Keputusan

Satu binary Rust per VPS menjalankan kolektor, Axum, API, dan aset UI. Tahap standalone dirilis lebih dulu. Hub dan agent memakai kontrak scope dan event yang sama, tetapi dibangun setelah standalone terbukti.

## Konsekuensi

- Tidak ada agregasi lintas VPS pada rilis pertama; operator membuka dashboard per host.
- Ekstraksi crate bersama atau transport hub–agent ditunda sampai ada konsumen kedua yang nyata.
- Service monitoring tetap memberi data lokal ketika jaringan pusat bermasalah.
