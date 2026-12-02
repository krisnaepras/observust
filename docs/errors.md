# Error tracking dan notifikasi

Observust menerima error dari aplikasi mana pun lewat HTTP. Aplikasi tidak perlu berada di VPS yang sama dengan hub; cukup bisa menjangkau endpoint HTTPS hub.

## 1. Buat token service

```bash
sudo observust token create \
  --project shop \
  --environment production \
  --service api \
  --name backend-api \
  --config /etc/observust/config.toml
```

Token hanya ditampilkan sekali. Service tidak harus sudah ada di blok `[[services]]`; token cukup untuk mengirim error. Tambahkan blok service jika ingin health check atau log lokal.

Token disimpan sebagai hash di SQLite. Daftar dan pencabutan:

```bash
sudo observust token list --config /etc/observust/config.toml
sudo observust token revoke --id 1 --config /etc/observust/config.toml
```

Simpan token sebagai environment variable di backend:

```bash
export OBSERVUST_TOKEN='obs_...'
```

## 2. Kirim error

```bash
curl --fail-with-body \
  -X POST https://monitoring.example.com/api/v1/error-events \
  -H "Authorization: Bearer ${OBSERVUST_TOKEN}" \
  -H "Content-Type: application/json" \
  --data '{
    "event_id": "evt-2026-12-02-001",
    "occurred_at": "2026-12-02T10:00:00Z",
    "error_type": "DatabaseTimeout",
    "message": "Query melewati batas waktu",
    "stacktrace": "at db::query (src/db.rs:12:4)",
    "release": "backend@1.4.2",
    "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
    "request_id": "req-123",
    "context": { "route": "/orders", "method": "POST" },
    "breadcrumbs": [
      { "at": "2026-12-02T09:59:58Z", "type": "http", "message": "POST /orders" }
    ]
  }'
```

| Field | Wajib | Catatan |
| --- | --- | --- |
| `event_id` | ya | Unik per service; pengiriman ulang dengan ID sama tidak menambah hitungan. |
| `occurred_at` | ya | RFC 3339 UTC; tidak lebih dari 5 menit di masa depan dan tidak lebih tua dari retensi. |
| `error_type` | ya | Nama stabil, mis. `DatabaseTimeout`; dipakai untuk grouping. |
| `message` | ya | Maksimum 16 KiB. |
| `stacktrace` | tidak | Maksimum 64 KiB; frame penting dipakai untuk fingerprint. |
| `release` | tidak | Versi aplikasi. |
| `trace_id`, `request_id` | tidak | Ditampilkan di detail issue. |
| `context` | tidak | JSON maksimum 16 KiB. |
| `breadcrumbs` | tidak | JSON maksimum 16 KiB. |

Respons `202` untuk event baru, `200` untuk event duplikat:

```json
{ "issue_id": 7, "duplicate": false, "status": "open" }
```

### Node.js

```js
await fetch(`${process.env.OBSERVUST_URL}/api/v1/error-events`, {
  method: "POST",
  headers: {
    Authorization: `Bearer ${process.env.OBSERVUST_TOKEN}`,
    "Content-Type": "application/json",
  },
  body: JSON.stringify({
    event_id: crypto.randomUUID(),
    occurred_at: new Date().toISOString(),
    error_type: error.name ?? "Error",
    message: error.message,
    stacktrace: error.stack,
    release: process.env.APP_VERSION,
    trace_id: traceId,
    request_id: requestId,
  }),
});
```

### Python

```python
import os, requests
from datetime import datetime, timezone

requests.post(
    f"{os.environ['OBSERVUST_URL']}/api/v1/error-events",
    headers={"Authorization": f"Bearer {os.environ['OBSERVUST_TOKEN']}"},
    json={
        "event_id": request_id,
        "occurred_at": datetime.now(timezone.utc).isoformat(),
        "error_type": type(error).__name__,
        "message": str(error),
        "release": os.environ.get("APP_VERSION"),
    },
    timeout=3,
)
```

Kirim dari jalur error handler, bukan dari request utama yang sedang gagal. Gunakan timeout pendek dan jangan biarkan kegagalan Observust menggagalkan request aplikasi.

## 3. Lihat dan selesaikan issue

Halaman **Errors** menampilkan issue terbuka, jumlah kejadian, service, release, dan stack trace. Tombol **Tandai selesai** mengubah status; event berikutnya dengan fingerprint sama membuka kembali issue dan mengirim alert regresi.

Endpoint yang dipakai UI:

- `GET /api/v1/errors/issues`
- `GET /api/v1/errors/issues/{id}`
- `POST /api/v1/errors/issues/{id}/resolve`

## 4. Notifikasi

Atur channel lewat environment, bukan menaruh token di TOML:

```bash
# /etc/observust/notifications.env
OBSERVUST_WEBHOOK_URL=https://hooks.example.com/observust
OBSERVUST_TELEGRAM_BOT_TOKEN=123456:...
OBSERVUST_TELEGRAM_CHAT_ID=123456789
```

Unit systemd contoh sudah membaca file tersebut:

```ini
EnvironmentFile=-/etc/observust/notifications.env
```

Batasi permission:

```bash
sudo chown root:observust /etc/observust/notifications.env
sudo chmod 0640 /etc/observust/notifications.env
sudo systemctl restart observust
```

Untuk Docker, tambahkan environment yang sama di Compose.

Webhook menerima JSON:

```json
{
  "source": "observust",
  "type": "issue_new",
  "project_id": "shop",
  "environment": "production",
  "service_id": "api",
  "title": "DatabaseTimeout",
  "message": "Query melewati batas waktu",
  "issue_id": 7,
  "url": "http://127.0.0.1:61234/errors",
  "text": "..."
}
```

Jenis alert:

- `issue_new` — issue pertama kali muncul;
- `issue_regression` — issue dibuka kembali setelah ditandai selesai;
- `service_down` — health check berpindah ke Down;
- `service_up` — health check pulih dari Down.

`dashboard_url` menentukan tautan di notifikasi. Jika dibiarkan kosong, Observust memakai alamat `listen` dengan host loopback.

## 5. Jaringan dan keamanan

- Kirim lewat HTTPS. Jika hub hanya di jaringan privat, gunakan WireGuard/Tailscale.
- Token hanya boleh dikirim sebagai header `Authorization`; jangan masukkan ke URL.
- Rate limit ingest adalah 120 event per menit per token; payload maksimum 64 KiB.
- Event error disimpan 30 hari; issue aggregate tetap tersedia untuk investigasi.
- Dashboard belum memiliki autentikasi aplikasi. Lindungi dengan reverse proxy/VPN.

## 6. Batas saat ini

- Stack trace dan context dikirim aplikasi; tidak ada pengambilan log remote otomatis.
- Belum ada SDK resmi; kontrak HTTP di atas stabil.
- Belum ada korelasi otomatis ke trace OpenTelemetry; gunakan `trace_id` sebagai kata kunci di Logs.
- Log penuh dari VPS lain membutuhkan agent/forwarder yang direncanakan pada tahap berikutnya.
