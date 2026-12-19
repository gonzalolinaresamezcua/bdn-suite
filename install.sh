#!/usr/bin/env bash
# BDN Suite installer for Ubuntu 22.04 / 24.04 / 26.04 LTS and ServerFlesk.
set -euo pipefail

LANG_UI="es"
MODULES="all"
PORT="8090"
DOMAIN=""
MODE="standalone"
NONINTERACTIVE=0
SEED=0
DOWNLOAD_URL="${BDN_SUITE_URL:-https://github.com/gonzalolinaresamezcua/bdn-suite/releases/latest/download/bdn-suite-linux-x86_64.tar.gz}"
PREFIX_BIN="/usr/local/bin"
ETC_DIR="/etc/bdn-suite"
DATA_DIR="/var/lib/bdn-suite"
SERVICE_NAME="bdn-suite.service"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || pwd)"
TMP_DIR=""
BIN_PATH=""

cleanup() {
  if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

usage() {
  cat <<'EOF'
BDN Suite installer / Instalador de BDN Suite

Usage / Uso:
  sudo ./install.sh [options]
  curl -fsSL https://raw.githubusercontent.com/gonzalolinaresamezcua/bdn-suite/main/install.sh | sudo bash
  curl -fsSL https://raw.githubusercontent.com/gonzalolinaresamezcua/bdn-suite/main/install.sh | sudo bash -s -- --mode serverflesk --domain empresa.es --lang es --modules crm,erp,bi

Options / Opciones:
  --lang es|en                 UI and installer language (default: es)
  --modules crm,erp,...|all    Enabled modules (default: all)
  --port 8090                  Listen port (default: 8090)
  --domain <domain>            Public domain (required for --mode serverflesk)
  --mode standalone|serverflesk
  --url <tarball_url>          Download URL for bdn-suite-linux-x86_64.tar.gz
  --seed-demo                  Load demo records after install
  --non-interactive            Do not prompt
  -h, --help                   Show this help
EOF
}

msg() {
  local es="$1" en="$2"
  if [[ "$LANG_UI" == "en" ]]; then
    printf '%s\n' "$en"
  else
    printf '%s\n' "$es"
  fi
}

die() {
  msg "$1" "$2" >&2
  exit 1
}

need_root() {
  if [[ "${EUID}" -ne 0 ]]; then
    die "Este instalador debe ejecutarse como root (sudo)." "This installer must run as root (sudo)."
  fi
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --lang) LANG_UI="${2:-}"; shift 2 ;;
      --modules) MODULES="${2:-}"; shift 2 ;;
      --port) PORT="${2:-}"; shift 2 ;;
      --domain) DOMAIN="${2:-}"; shift 2 ;;
      --mode) MODE="${2:-}"; shift 2 ;;
      --url) DOWNLOAD_URL="${2:-}"; shift 2 ;;
      --seed-demo) SEED=1; shift ;;
      --non-interactive) NONINTERACTIVE=1; shift ;;
      -h|--help) usage; exit 0 ;;
      *) die "Opción desconocida: $1" "Unknown option: $1" ;;
    esac
  done
}

prompt_if_needed() {
  if [[ "$NONINTERACTIVE" -eq 1 || ! -t 0 ]]; then
    return
  fi
  local answer
  read -r -p "$(msg "Idioma [es/en] ($LANG_UI): " "Language [es/en] ($LANG_UI): ")" answer || true
  [[ -n "${answer}" ]] && LANG_UI="$answer"
  read -r -p "$(msg "Módulos [all|crm,erp,...] ($MODULES): " "Modules [all|crm,erp,...] ($MODULES): ")" answer || true
  [[ -n "${answer}" ]] && MODULES="$answer"
  read -r -p "$(msg "Puerto ($PORT): " "Port ($PORT): ")" answer || true
  [[ -n "${answer}" ]] && PORT="$answer"
  read -r -p "$(msg "Modo [standalone|serverflesk] ($MODE): " "Mode [standalone|serverflesk] ($MODE): ")" answer || true
  [[ -n "${answer}" ]] && MODE="$answer"
  if [[ "$MODE" == "serverflesk" ]]; then
    read -r -p "$(msg "Dominio ($DOMAIN): " "Domain ($DOMAIN): ")" answer || true
    [[ -n "${answer}" ]] && DOMAIN="$answer"
  fi
}

validate() {
  [[ "$LANG_UI" == "es" || "$LANG_UI" == "en" ]] || die "Idioma no válido" "Invalid language"
  [[ "$MODE" == "standalone" || "$MODE" == "serverflesk" ]] || die "Modo no válido" "Invalid mode"
  [[ "$PORT" =~ ^[0-9]+$ ]] || die "Puerto no válido" "Invalid port"
  if [[ "$MODE" == "serverflesk" && -z "$DOMAIN" ]]; then
    die "ServerFlesk requiere --domain" "ServerFlesk requires --domain"
  fi
}

normalize_modules() {
  if [[ "$MODULES" == "all" ]]; then
    MODULES="bi,cpm,crm,erp,hcm,itsm,pm,scm"
  fi
  local IFS=','
  local out=()
  local m
  for m in $MODULES; do
    m="$(echo "$m" | tr '[:upper:]' '[:lower:]' | tr -d ' ')"
    case "$m" in
      crm|erp|cpm|hcm|bi|pm|scm|itsm) out+=("$m") ;;
      "") ;;
      *) die "Módulo desconocido: $m" "Unknown module: $m" ;;
    esac
  done
  MODULES="$(IFS=','; echo "${out[*]}")"
}

find_binary() {
  if [[ -x "$SCRIPT_DIR/bdn-suite" ]]; then
    BIN_PATH="$SCRIPT_DIR/bdn-suite"
    return
  elif [[ -x "$SCRIPT_DIR/target/release/bdn-suite" ]]; then
    BIN_PATH="$SCRIPT_DIR/target/release/bdn-suite"
    return
  fi

  command -v curl >/dev/null 2>&1 || die "Se requiere curl para descargar BDN Suite." "curl is required to download BDN Suite."
  command -v tar >/dev/null 2>&1 || die "Se requiere tar para extraer BDN Suite." "tar is required to extract BDN Suite."

  TMP_DIR="$(mktemp -d)"
  msg "Descargando BDN Suite desde $DOWNLOAD_URL..." "Downloading BDN Suite from $DOWNLOAD_URL..."
  curl -fsSL "$DOWNLOAD_URL" | tar -xz -C "$TMP_DIR"
  if [[ -x "$TMP_DIR/bdn-suite" ]]; then
    BIN_PATH="$TMP_DIR/bdn-suite"
  else
    die "No se encontró el binario bdn-suite en el paquete descargado." "bdn-suite binary not found in downloaded archive."
  fi
}

random_token() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex 24
  else
    head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n'
  fi
}

toml_modules() {
  local IFS=','
  local first=1
  printf '['
  local m
  for m in $MODULES; do
    if [[ $first -eq 1 ]]; then
      first=0
    else
      printf ', '
    fi
    printf '"%s"' "$m"
  done
  printf ']'
}

write_config() {
  local token="$1"
  local bind="0.0.0.0"
  if [[ "$MODE" == "serverflesk" ]]; then
    bind="127.0.0.1"
  fi
  cat > "$ETC_DIR/bdn-suite.toml" <<EOF
bind_host = "$bind"
port = $PORT
data_dir = "$DATA_DIR"
language = "$LANG_UI"
company_name = "BDN Suite"
enabled_modules = $(toml_modules)
auth_token = "$token"
admin_user = "admin"
EOF
  chmod 640 "$ETC_DIR/bdn-suite.toml"
  chown root:bdn-suite "$ETC_DIR/bdn-suite.toml"
}

write_service() {
  cat > "/etc/systemd/system/$SERVICE_NAME" <<'EOF'
[Unit]
Description=BDN Suite (Software Empresarial BDN)
After=network.target
Wants=network-online.target

[Service]
Type=simple
User=bdn-suite
Group=bdn-suite
WorkingDirectory=/var/lib/bdn-suite
ExecStart=/usr/local/bin/bdn-suite --config /etc/bdn-suite/bdn-suite.toml
Restart=on-failure
RestartSec=3
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictSUIDSGID=true
LockPersonality=true
MemoryDenyWriteExecute=true
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
ReadWritePaths=/var/lib/bdn-suite /etc/bdn-suite
SystemCallArchitectures=native

[Install]
WantedBy=multi-user.target
EOF
}

write_serverflesk_snippet() {
  local dir="/etc/nginx/fresk-apps/${DOMAIN}/server"
  mkdir -p "$dir"
  cat > "$dir/zz-bdn-suite.conf" <<EOF
# BDN Suite reverse proxy for ServerFlesk
# Does not change ServerFlesk listen ports or SSL certificates.
# The SPA uses relative URLs, so it works under /bdn-suite/.
location /bdn-suite/ {
    proxy_pass http://127.0.0.1:${PORT}/;
    proxy_http_version 1.1;
    proxy_set_header Host \$host;
    proxy_set_header X-Real-IP \$remote_addr;
    proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto \$scheme;
    proxy_read_timeout 60s;
}
EOF
  msg "Snippet Nginx escrito en $dir/zz-bdn-suite.conf" "Nginx snippet written to $dir/zz-bdn-suite.conf"
  msg "Recargue Nginx desde ServerFlesk cuando el dominio ya esté publicado." "Reload Nginx from ServerFlesk after the domain is already published."
}

main() {
  parse_args "$@"
  prompt_if_needed
  validate
  normalize_modules
  need_root

  find_binary
  local bin="$BIN_PATH"

  if ! id -u bdn-suite >/dev/null 2>&1; then
    useradd --system --home "$DATA_DIR" --shell /usr/sbin/nologin bdn-suite
  fi

  install -d -m 0750 -o bdn-suite -g bdn-suite "$DATA_DIR"
  install -d -m 0750 -o root -g bdn-suite "$ETC_DIR"
  install -m 0755 "$bin" "$PREFIX_BIN/bdn-suite"

  local token
  if [[ -f "$ETC_DIR/bdn-suite.toml" ]]; then
    token="$(awk -F' = ' '/^auth_token/ {gsub(/"/, "", $2); print $2}' "$ETC_DIR/bdn-suite.toml")"
    msg "Se conserva la configuración existente en $ETC_DIR/bdn-suite.toml" "Keeping existing configuration at $ETC_DIR/bdn-suite.toml"
  else
    token="$(random_token)"
    write_config "$token"
  fi

  write_service
  systemctl daemon-reload
  systemctl enable --now "$SERVICE_NAME"

  if [[ "$SEED" -eq 1 ]]; then
    sleep 1
    curl -fsS -X POST "http://127.0.0.1:${PORT}/api/seed" \
      -H "Authorization: Bearer ${token}" \
      -H "Content-Type: application/json" \
      -d '{"force":false}' >/dev/null || true
  fi

  if [[ "$MODE" == "serverflesk" ]]; then
    write_serverflesk_snippet
  fi

  msg "BDN Suite instalado." "BDN Suite installed."
  msg "Servicio: systemctl status bdn-suite" "Service: systemctl status bdn-suite"
  msg "Usuario: admin" "User: admin"
  msg "Token: $token" "Token: $token"
  if [[ "$MODE" == "standalone" ]]; then
    msg "URL: http://<host>:${PORT}/" "URL: http://<host>:${PORT}/"
  else
    msg "URL: https://${DOMAIN}/bdn-suite/" "URL: https://${DOMAIN}/bdn-suite/"
  fi
}

main "$@"
