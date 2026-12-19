#!/usr/bin/env bash
# BDN Suite installer for Ubuntu 22.04 / 24.04 / 26.04 LTS and ServerFlesk.
# Installer de BDN Suite para Ubuntu 22.04 / 24.04 / 26.04 LTS y ServerFlesk.
set -euo pipefail

LANG_UI="es"
MODULES="all"
PORT="8090"
PORT_SET=0
DOMAIN=""
MODE="standalone"
BASE_PATH="/bdn-suite"
NONINTERACTIVE=0
SEED=0
DOWNLOAD_URL="${BDN_SUITE_URL:-https://github.com/gonzalolinaresamezcua/bdn-suite/releases/latest/download/bdn-suite-linux-x86_64.tar.gz}"
PREFIX_BIN="/usr/local/bin"
ETC_DIR="/etc/bdn-suite"
DATA_DIR="/var/lib/bdn-suite"
SERVICE_NAME="bdn-suite.service"
# When piped through "curl | bash" there is no script file, so do not look for a local binary.
SCRIPT_DIR=""
if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd || true)"
fi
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
  curl -fsSL https://raw.githubusercontent.com/gonzalolinaresamezcua/bdn-suite/main/install.sh | sudo bash -s -- --mode serverflesk --domain tu-dominio.com --base-path /suite

Options / Opciones:
  --lang es|en                 UI and installer language (default: es)
  --modules crm,erp,...|all    Enabled modules (default: all)
  --port 8090                  Listen port (default: 8090)
  --mode standalone|serverflesk
                               standalone: listens on 0.0.0.0:PORT (default)
                               serverflesk: listens on 127.0.0.1 and writes the Nginx
                               reverse-proxy snippet, tests it (nginx -t) and reloads Nginx
  --domain <domain>            Public domain (required for --mode serverflesk)
  --base-path <path>           URL path where the Suite is served in serverflesk mode
                               (default: /bdn-suite). "suite", "/suite" and "/suite/"
                               all mean /suite. "/" is not allowed (the root belongs
                               to the site itself).
  --url <tarball_url>          Download URL for bdn-suite-linux-x86_64.tar.gz
  --seed-demo                  Load demo records after install
  --non-interactive            Do not prompt
  -h, --help                   Show this help

Re-running the installer is safe: it upgrades the binary, keeps the existing
configuration, data and token, and restarts the service.
Ejecutar el instalador de nuevo es seguro: actualiza el binario, conserva la
configuración, los datos y el token, y reinicia el servicio.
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
  msg "ERROR: $1" "ERROR: $2" >&2
  exit 1
}

warn() {
  msg "AVISO: $1" "WARNING: $2" >&2
}

need_root() {
  if [[ "${EUID}" -ne 0 ]]; then
    die "Este instalador debe ejecutarse como root (sudo)." "This installer must run as root (sudo)."
  fi
}

need_value() {
  # $1 = option name, $2 = value (must be present)
  if [[ $# -lt 2 ]]; then
    die "La opción $1 necesita un valor." "Option $1 requires a value."
  fi
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --lang) need_value "$@"; LANG_UI="$2"; shift 2 ;;
      --modules) need_value "$@"; MODULES="$2"; shift 2 ;;
      --port) need_value "$@"; PORT="$2"; PORT_SET=1; shift 2 ;;
      --domain) need_value "$@"; DOMAIN="$2"; shift 2 ;;
      --mode) need_value "$@"; MODE="$2"; shift 2 ;;
      --base-path) need_value "$@"; BASE_PATH="$2"; shift 2 ;;
      --url) need_value "$@"; DOWNLOAD_URL="$2"; shift 2 ;;
      --seed-demo) SEED=1; shift ;;
      --non-interactive) NONINTERACTIVE=1; shift ;;
      -h|--help) usage; exit 0 ;;
      *) die "Opción desconocida: $1 (use --help)" "Unknown option: $1 (use --help)" ;;
    esac
  done
}

prompt_if_needed() {
  if [[ "$NONINTERACTIVE" -eq 1 || ! -t 0 ]]; then
    return 0
  fi
  local answer=""
  read -r -p "$(msg "Idioma [es/en] ($LANG_UI): " "Language [es/en] ($LANG_UI): ")" answer || true
  if [[ -n "$answer" ]]; then LANG_UI="$answer"; fi
  read -r -p "$(msg "Módulos [all|crm,erp,...] ($MODULES): " "Modules [all|crm,erp,...] ($MODULES): ")" answer || true
  if [[ -n "$answer" ]]; then MODULES="$answer"; fi
  read -r -p "$(msg "Puerto ($PORT): " "Port ($PORT): ")" answer || true
  if [[ -n "$answer" ]]; then PORT="$answer"; PORT_SET=1; fi
  read -r -p "$(msg "Modo [standalone|serverflesk] ($MODE): " "Mode [standalone|serverflesk] ($MODE): ")" answer || true
  if [[ -n "$answer" ]]; then MODE="$answer"; fi
  if [[ "$MODE" == "serverflesk" ]]; then
    read -r -p "$(msg "Dominio ($DOMAIN): " "Domain ($DOMAIN): ")" answer || true
    if [[ -n "$answer" ]]; then DOMAIN="$answer"; fi
    read -r -p "$(msg "Ruta base [$BASE_PATH]: " "Base path [$BASE_PATH]: ")" answer || true
    if [[ -n "$answer" ]]; then BASE_PATH="$answer"; fi
  fi
}

# Turns "suite", "/suite", "/suite/" or "//suite//" into "/suite".
normalize_base_path() {
  local p="$BASE_PATH"
  p="${p#"${p%%[![:space:]]*}"}"   # trim leading whitespace
  p="${p%"${p##*[![:space:]]}"}"   # trim trailing whitespace
  while [[ "$p" == *//* ]]; do
    p="${p//\/\//\/}"
  done
  p="/${p#/}"
  p="${p%/}"
  if [[ -z "$p" ]]; then
    die "--base-path / no está permitido: la raíz del dominio pertenece al propio sitio de ServerFlesk. Use una subruta, p. ej. --base-path /suite." \
        "--base-path / is not allowed: the domain root belongs to the ServerFlesk site itself. Use a subpath, e.g. --base-path /suite."
  fi
  if [[ ! "$p" =~ ^(/[A-Za-z0-9._~-]+)+$ || "$p" == *"/.."* || "$p" == *"/./"* || "$p" == */. ]]; then
    die "Ruta base no válida: '$BASE_PATH' (solo letras, números, . _ ~ - y /)." \
        "Invalid base path: '$BASE_PATH' (only letters, digits, . _ ~ - and / are allowed)."
  fi
  BASE_PATH="$p"
}

validate() {
  [[ "$LANG_UI" == "es" || "$LANG_UI" == "en" ]] || die "Idioma no válido: $LANG_UI (use es o en)" "Invalid language: $LANG_UI (use es or en)"
  [[ "$MODE" == "standalone" || "$MODE" == "serverflesk" ]] || die "Modo no válido: $MODE (use standalone o serverflesk)" "Invalid mode: $MODE (use standalone or serverflesk)"
  if [[ ! "$PORT" =~ ^[0-9]+$ ]] || (( 10#$PORT < 1 || 10#$PORT > 65535 )); then
    die "Puerto no válido: $PORT (1-65535)" "Invalid port: $PORT (1-65535)"
  fi
  PORT=$((10#$PORT))
  if [[ "$MODE" == "serverflesk" ]]; then
    if [[ -z "$DOMAIN" ]]; then
      die "ServerFlesk requiere --domain" "ServerFlesk requires --domain"
    fi
    if [[ ! "$DOMAIN" =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]]; then
      die "Dominio no válido: $DOMAIN" "Invalid domain: $DOMAIN"
    fi
    normalize_base_path
  fi
}

preflight() {
  command -v systemctl >/dev/null 2>&1 || die "Se requiere systemd (systemctl)." "systemd (systemctl) is required."
  if [[ "$MODE" == "serverflesk" ]]; then
    command -v nginx >/dev/null 2>&1 || die "No se encontró nginx. El modo serverflesk necesita Nginx instalado." "nginx not found. serverflesk mode needs Nginx installed."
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
  if [[ ${#out[@]} -eq 0 ]]; then
    die "Debe habilitar al menos un módulo." "At least one module must be enabled."
  fi
  MODULES="$(IFS=','; echo "${out[*]}")"
}

find_binary() {
  if [[ -n "$SCRIPT_DIR" && -x "$SCRIPT_DIR/bdn-suite" ]]; then
    BIN_PATH="$SCRIPT_DIR/bdn-suite"
    return
  elif [[ -n "$SCRIPT_DIR" && -x "$SCRIPT_DIR/target/release/bdn-suite" ]]; then
    BIN_PATH="$SCRIPT_DIR/target/release/bdn-suite"
    return
  fi

  command -v curl >/dev/null 2>&1 || die "Se requiere curl (sudo apt-get install -y curl ca-certificates)." "curl is required (sudo apt-get install -y curl ca-certificates)."
  command -v tar >/dev/null 2>&1 || die "Se requiere tar (sudo apt-get install -y tar)." "tar is required (sudo apt-get install -y tar)."
  case "$(uname -m)" in
    x86_64|amd64) ;;
    *) die "El paquete oficial es solo para Linux x86-64 (esta máquina: $(uname -m))." "The official package is for Linux x86-64 only (this machine: $(uname -m))." ;;
  esac

  TMP_DIR="$(mktemp -d)"
  msg "Descargando BDN Suite desde $DOWNLOAD_URL ..." "Downloading BDN Suite from $DOWNLOAD_URL ..."
  if ! curl -fsSL --retry 3 --connect-timeout 20 -o "$TMP_DIR/bdn-suite.tar.gz" "$DOWNLOAD_URL"; then
    die "No se pudo descargar $DOWNLOAD_URL (revise la conexión y que ca-certificates esté instalado)." \
        "Could not download $DOWNLOAD_URL (check your connection and that ca-certificates is installed)."
  fi
  if ! tar -xzf "$TMP_DIR/bdn-suite.tar.gz" -C "$TMP_DIR"; then
    die "El archivo descargado no es un .tar.gz válido." "The downloaded file is not a valid .tar.gz."
  fi
  if [[ -f "$TMP_DIR/bdn-suite" ]]; then
    chmod +x "$TMP_DIR/bdn-suite"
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

wait_for_service() {
  for _ in $(seq 1 20); do
    if curl -s -o /dev/null --max-time 2 "http://127.0.0.1:${PORT}/"; then
      return 0
    fi
    sleep 1
  done
  return 1
}

# Writes the Nginx snippet, tests it and reloads Nginx.
# If anything fails the previous snippet is restored (or the new one removed),
# so Nginx is never left with a broken configuration. Returns non-zero on failure.
apply_serverflesk_nginx() {
  local dir="/etc/nginx/fresk-apps/${DOMAIN}/server"
  local file="$dir/zz-bdn-suite.conf"
  local backup="" nginx_out=""

  mkdir -p "$dir"
  if [[ -f "$file" ]]; then
    backup="$(mktemp)"
    cp -p "$file" "$backup"
  fi

  cat > "$file" <<EOF
# BDN Suite reverse proxy for ServerFlesk (generated by install.sh)
# Does not change ServerFlesk listen ports or SSL certificates.
# The SPA uses relative URLs, so it works under any base path.
location = ${BASE_PATH} {
    return 301 ${BASE_PATH}/;
}
location ${BASE_PATH}/ {
    proxy_pass http://127.0.0.1:${PORT}/;
    proxy_http_version 1.1;
    proxy_set_header Host \$host;
    proxy_set_header X-Real-IP \$remote_addr;
    proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto \$scheme;
    proxy_read_timeout 60s;
}
EOF
  msg "Snippet Nginx escrito en $file" "Nginx snippet written to $file"

  if nginx_out="$(nginx -t 2>&1)"; then
    if systemctl reload nginx; then
      msg "Nginx: configuración válida (nginx -t) y recargado (systemctl reload nginx)." "Nginx: configuration OK (nginx -t) and reloaded (systemctl reload nginx)."
      [[ -n "$backup" ]] && rm -f "$backup"
      return 0
    fi
    nginx_out="systemctl reload nginx failed"
  fi

  # Failure: roll back so Nginx is never left broken.
  if [[ -n "$backup" ]]; then
    cat "$backup" > "$file"
    rm -f "$backup"
    msg "Se restauró el snippet anterior $file" "Previous snippet restored at $file"
  else
    rm -f "$file"
    msg "Se eliminó el snippet nuevo $file" "Removed the new snippet $file"
  fi
  printf '%s\n' "$nginx_out" >&2
  if ! nginx -t >/dev/null 2>&1; then
    warn "Nginx ya tenía errores de configuración ajenos a BDN Suite; revíselos con: nginx -t" \
         "Nginx has configuration errors unrelated to BDN Suite; check them with: nginx -t"
  fi
  return 1
}

main() {
  parse_args "$@"
  prompt_if_needed
  validate
  normalize_modules
  need_root
  preflight

  find_binary
  local bin="$BIN_PATH"

  if ! id -u bdn-suite >/dev/null 2>&1; then
    useradd --system --home "$DATA_DIR" --shell /usr/sbin/nologin bdn-suite
  fi

  install -d -m 0750 -o bdn-suite -g bdn-suite "$DATA_DIR"
  install -d -m 0750 -o root -g bdn-suite "$ETC_DIR"
  # Install to a temp name and rename, so upgrading a running binary never fails with "Text file busy".
  install -m 0755 "$bin" "$PREFIX_BIN/bdn-suite.new"
  mv -f "$PREFIX_BIN/bdn-suite.new" "$PREFIX_BIN/bdn-suite"

  local token
  if [[ -f "$ETC_DIR/bdn-suite.toml" ]]; then
    token="$(awk -F' = ' '/^auth_token/ {gsub(/"/, "", $2); print $2}' "$ETC_DIR/bdn-suite.toml")"
    [[ -n "$token" ]] || die "No se pudo leer auth_token de $ETC_DIR/bdn-suite.toml" "Could not read auth_token from $ETC_DIR/bdn-suite.toml"
    local cfg_port
    cfg_port="$(awk -F' = ' '/^port/ {gsub(/[ "]/, "", $2); print $2}' "$ETC_DIR/bdn-suite.toml")"
    if [[ "$cfg_port" =~ ^[0-9]+$ && "$cfg_port" != "$PORT" ]]; then
      if [[ "$PORT_SET" -eq 1 ]]; then
        warn "Se conserva el puerto $cfg_port de la configuración existente (edite $ETC_DIR/bdn-suite.toml para cambiarlo)." \
             "Keeping port $cfg_port from the existing configuration (edit $ETC_DIR/bdn-suite.toml to change it)."
      fi
      PORT="$cfg_port"
    fi
    msg "Se conserva la configuración existente en $ETC_DIR/bdn-suite.toml" "Keeping existing configuration at $ETC_DIR/bdn-suite.toml"
  else
    token="$(random_token)"
    write_config "$token"
  fi

  write_service
  systemctl daemon-reload
  systemctl enable "$SERVICE_NAME" >/dev/null 2>&1
  systemctl restart "$SERVICE_NAME"

  if wait_for_service; then
    if [[ "$SEED" -eq 1 ]]; then
      curl -fsS -X POST "http://127.0.0.1:${PORT}/api/seed" \
        -H "Authorization: Bearer ${token}" \
        -H "Content-Type: application/json" \
        -d '{"force":false}' >/dev/null || warn "No se pudieron cargar los datos demo." "Could not load demo data."
    fi
  else
    warn "El servicio no responde aún en el puerto $PORT; revise: journalctl -u bdn-suite -n 50" \
         "The service is not answering on port $PORT yet; check: journalctl -u bdn-suite -n 50"
  fi

  local nginx_ok=1
  if [[ "$MODE" == "serverflesk" ]]; then
    apply_serverflesk_nginx || nginx_ok=0
  fi

  msg "BDN Suite instalado." "BDN Suite installed."
  msg "Servicio: systemctl status bdn-suite" "Service: systemctl status bdn-suite"
  msg "Usuario: admin" "User: admin"
  msg "Token: $token" "Token: $token"
  if [[ "$MODE" == "standalone" ]]; then
    msg "URL: http://<host>:${PORT}/" "URL: http://<host>:${PORT}/"
  elif [[ "$nginx_ok" -eq 1 ]]; then
    msg "URL: https://${DOMAIN}${BASE_PATH}/" "URL: https://${DOMAIN}${BASE_PATH}/"
  else
    msg "BDN Suite funciona en local: http://127.0.0.1:${PORT}/" "BDN Suite is running locally: http://127.0.0.1:${PORT}/"
    die "No se aplicó la configuración de Nginx (se revirtió, Nginx sigue como estaba). Corrija el error de arriba y vuelva a ejecutar el instalador." \
        "The Nginx configuration was not applied (rolled back, Nginx is unchanged). Fix the error above and re-run the installer."
  fi
}

main "$@"
