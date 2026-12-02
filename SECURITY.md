# Security Policy

## Melaporkan kerentanan

Gunakan **GitHub Security Advisories** pada halaman Security repositori ini.
Jangan membuka issue publik untuk kerentanan yang belum diperbaiki.

Jika Advisory tidak tersedia, hubungi pemelihara melalui alamat yang tercatat
di commit Git. Sertakan versi Observust, langkah reproduksi, dan dampaknya.

## Versi yang didukung

Rilis `0.1.x` menerima perbaikan keamanan. Versi lama hanya didukung jika
masih dipakai oleh instalasi yang dilaporkan.

## Catatan keamanan

- Observust default listen di loopback. Jangan membuka dashboard langsung ke
  internet tanpa reverse proxy HTTPS dan autentikasi operator.
- Akses Docker socket dan grup `docker` setara akses root pada host.
- Verifikasi checksum artefak rilis sebelum instalasi.
