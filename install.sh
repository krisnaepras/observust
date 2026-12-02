#!/usr/bin/env bash
set -Eeuo pipefail

# Installer systemd untuk monitoring-rust.
# Nilai __REPO__ diganti otomatis oleh workflow rilis dengan owner/repo GitHub.
DEFAULT_REPO="__REPO__"
DEFAULT_VERSION="__DEFAULT_VERSION__"
REPO="${MONITORING_RUST_REPO:-$DEFAULT_REPO}"
if [ "$DEFAULT_VERSION" = "__DEFAULT_VERSION__" ]; then
    DEFAULT_VERSION="latest"
fi
VERSION="${MONITORING_RUST_VERSION:-$DEFAULT_VERSION}"
PREFIX="${MONITORING_RUST_PREFIX:-/usr/local}"
CONFIG_DIR="/etc/monitoring-rust"
DATA_DIR="/var/lib/monitoring-rust"
SERVICE_NAME="monitoring-rust"
SERVICE_USER="monitoring-rust"
CONFIG_FILE="$CONFIG_DIR/config.toml"
UNIT_DEST="/etc/systemd/system/$SERVICE_NAME.service"
BIN_DIR=""
BIN=""

START=0
NO_SYSTEMD=0
UNINSTALL=0
PURGE=0
DRY_RUN=0
ARCHIVE=""
TMP=""

usage() {
    cat <<'EOF'
Pasang, tingkatkan, atau hapus monitoring-rust.

Pemakaian:
  curl -fsSL .../install.sh | sudo bash
  curl -fsSL .../install.sh | sudo bash -s -- --start
  sudo bash install.sh --uninstall
  bash install.sh --no-systemd --prefix "$HOME/.local"

Opsi:
  --repo OWNER/REPO   Repo GitHub sumber rilis (default: nilai yang dirender CI)
  --version VERSI     Tag rilis, mis. 0.1.0 (default: latest)
  --prefix PATH       Lokasi binary (default: /usr/local)
  --start             Aktifkan dan jalankan service setelah doctor berhasil
  --no-systemd        Hanya pasang binary, tanpa user/config/unit systemd
  --archive PATH      Pakai tarball lokal + PATH.sha256, tanpa unduh
  --uninstall         Hentikan service dan hapus binary serta unit
  --purge             Dengan --uninstall: hapus juga config, database, dan user
  --dry-run           Tampilkan rencana tanpa mengubah sistem
  -h, --help          Tampilkan bantuan ini

Contoh:
  curl -fsSL https://github.com/OWNER/monitoring-rust/releases/latest/download/install.sh | sudo bash
  sudo bash install.sh --repo OWNER/monitoring-rust --version 0.1.0 --start
EOF
}

info() { printf '%s\n' "$*"; }
warn() { printf 'peringatan: %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "perintah '$1' tidak ditemukan"; }

cleanup() {
    if [ -n "$TMP" ] && [ -d "$TMP" ]; then
        rm -rf "$TMP"
    fi
}
trap cleanup EXIT

parse_args() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --repo) [ $# -ge 2 ] || die "--repo membutuhkan OWNER/REPO"; REPO="$2"; shift 2 ;;
            --version) [ $# -ge 2 ] || die "--version membutuhkan tag"; VERSION="$2"; shift 2 ;;
            --prefix) [ $# -ge 2 ] || die "--prefix membutuhkan path"; PREFIX="$2"; shift 2 ;;
            --archive) [ $# -ge 2 ] || die "--archive membutuhkan path"; ARCHIVE="$2"; shift 2 ;;
            --start) START=1; shift ;;
            --no-systemd) NO_SYSTEMD=1; shift ;;
            --uninstall) UNINSTALL=1; shift ;;
            --purge) UNINSTALL=1; PURGE=1; shift ;;
            --dry-run) DRY_RUN=1; shift ;;
            -h|--help) usage; exit 0 ;;
            *) die "argumen tidak dikenal: $1 (lihat --help)" ;;
        esac
    done
    case "$PREFIX" in
        /*) ;;
        *) die "--prefix harus berupa path absolut" ;;
    esac
    if [ "$VERSION" != "latest" ] && ! [[ "$VERSION" =~ ^v?[0-9A-Za-z._-]+$ ]]; then
        die "format --version tidak valid: $VERSION"
    fi
    if [ "$REPO" != "__REPO__" ] && ! [[ "$REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]; then
        die "format --repo tidak valid: $REPO"
    fi
    if [ "$START" -eq 1 ] && [ "$NO_SYSTEMD" -eq 1 ]; then
        die "--start tidak bisa dipakai bersama --no-systemd"
    fi
    if [ "$PURGE" -eq 1 ] && [ "$UNINSTALL" -eq 0 ]; then
        die "--purge hanya berlaku dengan --uninstall"
    fi
}

detect_target() {
    need uname
    [ "$(uname -s)" = "Linux" ] || die "installer ini hanya untuk Linux"
    case "$(uname -m)" in
        x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
        aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
        *) die "arsitektur belum didukung: $(uname -m)" ;;
    esac
    if [ -e /lib/ld-musl-x86_64.so.1 ] || [ -e /lib/ld-musl-aarch64.so.1 ]; then
        die "binary musl belum tersedia untuk rilis ini; gunakan host glibc atau build dari source"
    fi
    info "platform: $TARGET"
}

sha256_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        die "sha256sum atau shasum diperlukan untuk verifikasi unduhan"
    fi
}

download() {
    need curl
    info "mengunduh $1"
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 --connect-timeout 10 -o "$2" "$1" \
        || die "unduhan gagal: $1"
}

verify_archive() {
    local checksum_file="$1" archive="$2" expected actual
    [ -f "$checksum_file" ] || die "file checksum tidak ditemukan: $checksum_file"
    expected=$(awk '{print $1; exit}' "$checksum_file")
    [ "${#expected}" -eq 64 ] || die "format checksum tidak valid: $checksum_file"
    actual=$(sha256_file "$archive")
    if [ "$expected" != "$actual" ]; then
        die "checksum tidak cocok untuk $archive"
    fi
    info "checksum SHA256 terverifikasi"
}

ensure_user() {
    if ! getent group "$SERVICE_USER" >/dev/null 2>&1; then
        info "membuat grup $SERVICE_USER"
        groupadd --system "$SERVICE_USER"
    fi
    if ! id -u "$SERVICE_USER" >/dev/null 2>&1; then
        info "membuat user $SERVICE_USER"
        useradd --system --gid "$SERVICE_USER" --home-dir "$DATA_DIR" \
            --shell /usr/sbin/nologin --no-create-home "$SERVICE_USER"
    fi
}

ensure_config() {
    local host_id
    host_id=$(hostname -s 2>/dev/null || printf 'vps-01')
    host_id=$(printf '%s' "$host_id" | tr -cd 'A-Za-z0-9._-' | cut -c1-64)
    [ -n "$host_id" ] || host_id="vps-01"
    install -d -m 0750 -o root -g "$SERVICE_USER" "$CONFIG_DIR"
    install -d -m 0750 -o "$SERVICE_USER" -g "$SERVICE_USER" "$DATA_DIR"
    if [ -f "$CONFIG_FILE" ]; then
        info "config dipertahankan: $CONFIG_FILE"
        return
    fi
    local tmp_config
    tmp_config=$(mktemp)
    cat > "$tmp_config" <<EOF
# Konfigurasi awal dibuat oleh installer.
# Tambahkan [[services]] lalu jalankan: sudo monitoring-rust doctor --config $CONFIG_FILE

[server]
listen = "127.0.0.1:61234"
max_sse_connections = 16

[database]
path = "$DATA_DIR/monitor.db"
retention_days = 7

[host]
id = "$host_id"
EOF
    install -m 0640 -o root -g "$SERVICE_USER" "$tmp_config" "$CONFIG_FILE"
    rm -f "$tmp_config"
    info "config awal dibuat: $CONFIG_FILE"
}

install_binary() {
    local candidate="$1"
    install -d -m 0755 "$BIN_DIR"
    if [ -f "$BIN" ]; then
        cp -a "$BIN" "$BIN.bak"
        info "binary lama dicadangkan: $BIN.bak"
    fi
    install -m 0755 "$candidate" "$BIN.new"
    mv -f "$BIN.new" "$BIN"
    info "binary terpasang: $BIN"
}

install_unit() {
    local unit_source="$1" unit_tmp escaped_bin
    escaped_bin=${BIN//&/\\&}
    escaped_bin=${escaped_bin//|/\\|}
    unit_tmp=$(mktemp)
    sed "s|/usr/local/bin/monitoring-rust|$escaped_bin|g" "$unit_source" > "$unit_tmp"
    install -m 0644 "$unit_tmp" "$UNIT_DEST"
    rm -f "$unit_tmp"
    systemctl daemon-reload
    info "unit systemd terpasang: $UNIT_DEST"
}

rollback_binary() {
    if [ -f "$BIN.bak" ]; then
        install -m 0755 "$BIN.bak" "$BIN"
        warn "binary lama dipulihkan"
        if systemctl is-active --quiet "$SERVICE_NAME"; then
            systemctl restart "$SERVICE_NAME" || true
        fi
    fi
}

uninstall() {
    if [ "$NO_SYSTEMD" -eq 0 ]; then
        [ "$EUID" -eq 0 ] || die "uninstall systemd membutuhkan sudo"
        if command -v systemctl >/dev/null 2>&1; then
            systemctl stop "$SERVICE_NAME" 2>/dev/null || true
            systemctl disable "$SERVICE_NAME" 2>/dev/null || true
        fi
        rm -f "$UNIT_DEST"
        if command -v systemctl >/dev/null 2>&1; then
            systemctl daemon-reload || true
        fi
        rm -f "$BIN" "$BIN.bak" "$BIN.new"
        if [ "$PURGE" -eq 1 ]; then
            warn "menghapus config dan database di $CONFIG_DIR dan $DATA_DIR"
            rm -rf "$CONFIG_DIR" "$DATA_DIR"
            local user_home
            user_home=$(getent passwd "$SERVICE_USER" 2>/dev/null | cut -d: -f6 || true)
            if [ "$user_home" = "$DATA_DIR" ]; then
                userdel "$SERVICE_USER" 2>/dev/null || true
            elif [ -n "$user_home" ]; then
                warn "user $SERVICE_USER tidak dihapus karena home-nya $user_home"
            fi
        else
            info "config dan database dipertahankan (gunakan --purge untuk menghapus)"
        fi
        info "monitoring-rust dihapus"
    else
        rm -f "$BIN" "$BIN.bak" "$BIN.new"
        info "binary dihapus: $BIN"
    fi
}

resolve_paths() {
    BIN_DIR="$PREFIX/bin"
    BIN="$BIN_DIR/$SERVICE_NAME"
}

main() {
    parse_args "$@"
    resolve_paths
    if [ "$UNINSTALL" -eq 1 ]; then
        if [ "$DRY_RUN" -eq 1 ]; then
            if [ "$NO_SYSTEMD" -eq 0 ]; then
                info "dry-run: akan menghapus $BIN dan $UNIT_DEST"
            else
                info "dry-run: akan menghapus $BIN"
            fi
            if [ "$PURGE" -eq 1 ]; then
                info "dry-run: akan menghapus $CONFIG_DIR, $DATA_DIR, dan user $SERVICE_USER"
            fi
            return
        fi
        if [ "$NO_SYSTEMD" -eq 0 ] && [ "$EUID" -ne 0 ]; then
            die "jalankan uninstall dengan sudo"
        fi
        uninstall
        return
    fi

    if [ "$NO_SYSTEMD" -eq 0 ] && [ "$EUID" -ne 0 ] && [ "$DRY_RUN" -eq 0 ]; then
        die "instalasi systemd membutuhkan root. Jalankan: curl ... | sudo bash"
    fi
    detect_target

    local archive_name archive_url checksum_url
    archive_name="monitoring-rust-${TARGET}.tar.gz"
    if [ -n "$ARCHIVE" ]; then
        [ -f "$ARCHIVE" ] || die "arsip tidak ditemukan: $ARCHIVE"
        checksum_file="${ARCHIVE}.sha256"
        [ -f "$checksum_file" ] || die "checksum tidak ditemukan: ${ARCHIVE}.sha256"
        info "mode arsip lokal: $ARCHIVE"
    else
        [ "$REPO" != "__REPO__" ] && [ -n "$REPO" ] \
            || die "installer belum dirender. Gunakan installer dari halaman Releases atau set MONITORING_RUST_REPO=OWNER/REPO"
        case "$REPO" in
            */*) ;;
            *) die "--repo harus berformat OWNER/REPO" ;;
        esac
        if [ "$VERSION" = "latest" ]; then
            archive_url="https://github.com/$REPO/releases/latest/download/$archive_name"
        else
            archive_url="https://github.com/$REPO/releases/download/v${VERSION#v}/$archive_name"
        fi
        checksum_url="${archive_url}.sha256"
    fi

    if [ "$DRY_RUN" -eq 1 ]; then
        info "dry-run: tidak ada perubahan"
        if [ -n "$ARCHIVE" ]; then
            info "arsip: $ARCHIVE"
        else
            info "arsip: $archive_url"
        fi
        info "target: $TARGET, binary: $BIN, config: $CONFIG_DIR, data: $DATA_DIR, start: $START"
        return
    fi

    TMP=$(mktemp -d)
    if [ -z "$ARCHIVE" ]; then
        ARCHIVE="$TMP/$archive_name"
        checksum_file="$TMP/$archive_name.sha256"
        download "$archive_url" "$ARCHIVE"
        download "$checksum_url" "$checksum_file"
    fi
    verify_archive "$checksum_file" "$ARCHIVE"

    need tar
    tar -xzf "$ARCHIVE" -C "$TMP"
    candidate=$(find "$TMP" -type f -name "$SERVICE_NAME" -print -quit)
    unit_source=$(find "$TMP" -type f -name "$SERVICE_NAME.service" -print -quit)
    [ -n "$candidate" ] || die "binary tidak ditemukan di dalam arsip"
    [ -x "$candidate" ] || die "binary di dalam arsip tidak dapat dieksekusi"
    info "versi arsip: $("$candidate" --version)"

    install_binary "$candidate"

    if [ "$NO_SYSTEMD" -eq 1 ]; then
        info "selesai (tanpa systemd). Jalankan: $BIN run --config <path>"
        return
    fi

    need systemctl
    [ -d /run/systemd/system ] || die "systemd tidak aktif; gunakan --no-systemd untuk memasang binary saja"
    [ -n "$unit_source" ] || die "unit systemd tidak ditemukan di dalam arsip"
    ensure_user
    ensure_config
    install_unit "$unit_source"

    if command -v runuser >/dev/null 2>&1 && [ "$EUID" -eq 0 ]; then
        if ! runuser -u "$SERVICE_USER" -- "$BIN" doctor --config "$CONFIG_FILE"; then
            rollback_binary
            die "doctor gagal sebagai $SERVICE_USER; service tidak dijalankan"
        fi
    elif ! "$BIN" doctor --config "$CONFIG_FILE"; then
        rollback_binary
        die "doctor gagal; service tidak dijalankan"
    fi
    if ! grep -q '^\[\[services\]\]' "$CONFIG_FILE"; then
        warn "config belum berisi [[services]]; dashboard akan kosong sampai layanan ditambahkan"
    fi

    local was_active=0
    if systemctl is-active --quiet "$SERVICE_NAME"; then
        was_active=1
    fi
    if [ "$START" -eq 1 ]; then
        systemctl enable "$SERVICE_NAME"
    fi
    if [ "$START" -eq 1 ] || [ "$was_active" -eq 1 ]; then
        if ! systemctl restart "$SERVICE_NAME"; then
            rollback_binary
            die "service gagal dijalankan; periksa journalctl -u $SERVICE_NAME"
        fi
        info "service berjalan. Status: systemctl status $SERVICE_NAME"
    else
        info "service belum dijalankan."
        info "Langkah berikutnya:"
        info "  1. sudoedit $CONFIG_FILE"
        info "  2. sudo monitoring-rust doctor --config $CONFIG_FILE"
        info "  3. sudo systemctl enable --now $SERVICE_NAME"
    fi
    info "selesai. Config: $CONFIG_FILE, data: $DATA_DIR"
}

main "$@"
