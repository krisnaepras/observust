# Changelog

Perubahan penting untuk operator dan kontributor. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan versi mengikuti [SemVer](https://semver.org/lang/id/). Selama perencanaan, entri berada di `[Unreleased]`; versi `1.0.0` ditetapkan saat tahap standalone dinyatakan siap rilis.

## [Unreleased]

### Ditambahkan

- Struktur `docs/` dengan indeks dokumentasi dan aturan pemeliharaannya.
- [TODO.md](TODO.md) sebagai sumber status pekerjaan.
- [CHANGELOG.md](CHANGELOG.md) sebagai riwayat perubahan.
- [ADR](decisions/README.md) 0001–0004 beserta templat dan aturan penggantian.
- Target lightweight dan high performance dengan anggaran sumber daya di [SPEC §9](spec/SPEC.md#9-anggaran-lightweight-dan-performa).
- Baseline repositori git dengan `.gitignore`, `.gitattributes`, dan `.editorconfig`.

### Diubah

- `SPEC.md` dipindah ke `docs/spec/SPEC.md` dan `DESIGN.md` ke `docs/design/DESIGN.md`.
- README, docs index, dan AGENTS menunjuk ke lokasi baru serta indeks ADR.
- README, DESIGN, dan AGENTS menjadikan anggaran sumber daya sebagai batas rilis.
- Urutan implementasi di README diganti tautan ke TODO agar tidak ada dua daftar pekerjaan.
