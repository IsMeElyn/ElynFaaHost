#!/usr/bin/env bash
set -Eeuo pipefail

REPO_URL="${ELYNS_INSTALL_REPO:-https://github.com/IsMeElyn/ElynFaaHost.git}"
INSTALL_REF="${ELYNS_INSTALL_REF:-feature/docker-runtime}"
PREFIX="${ELYNS_INSTALL_PREFIX:-/opt/elynfaahost}"
PANEL_HOST="${ELYNS_HOST:-127.0.0.1}"
PANEL_PORT="${ELYNS_PORT:-8080}"
DRY_RUN=0
SKIP_DOCKER=0
ASSUME_YES=0
REUSE_CHECKOUT=0
RESUME=0

usage() {
  cat <<'EOF'
Usage: bash scripts/install.sh [options]

Installs ElynFaaHost panel + dashboard + local node on supported Debian-family Linux.
Run as root. Review the script before running it from a remote URL.

Options:
  --dry-run          Show the host changes without applying them
  --ref REF          Git branch or tag to install (default: feature/docker-runtime)
  --prefix PATH      Source/build directory (default: /opt/elynfaahost)
  --host ADDRESS     Panel bind address (default: 127.0.0.1)
  --port PORT        Panel port (default: 8080)
  --skip-docker      Do not install/enable docker.io or enroll a local node
  --resume           Resume node enrollment after a partial install
  -y, --yes          Skip the confirmation prompt (for unattended installs)
  -h, --help         Show this help

Environment overrides: ELYNS_INSTALL_REPO, ELYNS_INSTALL_REF, ELYNS_INSTALL_PREFIX,
ELYNS_HOST, ELYNS_PORT.
EOF
}

while (($#)); do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --skip-docker) SKIP_DOCKER=1 ;;
    --resume) RESUME=1 ;;
    -y|--yes) ASSUME_YES=1 ;;
    --ref) (($# >= 2)) || { echo "--ref requires a value" >&2; exit 2; }; INSTALL_REF="$2"; shift ;;
    --prefix) (($# >= 2)) || { echo "--prefix requires a value" >&2; exit 2; }; PREFIX="$2"; shift ;;
    --host) (($# >= 2)) || { echo "--host requires a value" >&2; exit 2; }; PANEL_HOST="$2"; shift ;;
    --port) (($# >= 2)) || { echo "--port requires a value" >&2; exit 2; }; PANEL_PORT="$2"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

log() { printf '[elyn-installer] %s\n' "$*"; }
fail() { printf '[elyn-installer] ERROR: %s\n' "$*" >&2; exit 1; }

resume_install() {
  ((EUID == 0)) || fail "run as root"
  [[ -r /etc/elynfaahost/panel.env && -x /usr/local/bin/elynfaahost-panel ]] || fail "partial panel installation was not found"
  [[ -r /etc/systemd/system/elynfaahost-panel.service ]] || fail "panel systemd unit is missing"
  [[ -r /etc/systemd/system/elynfaahost-node.service ]] || fail "node systemd unit is missing; install did not configure a local Docker node"

  local panel_port bootstrap_token busy healthy node_payload node_response node_values node_id node_token
  panel_port="$(sed -n 's/^ELYNS_PORT=//p' /etc/elynfaahost/panel.env | head -n1)"
  bootstrap_token="$(sed -n 's/^ELYNS_BOOTSTRAP_TOKEN=//p' /etc/elynfaahost/panel.env | head -n1)"
  [[ "$panel_port" =~ ^[0-9]{1,5}$ && "$bootstrap_token" =~ ^[A-Fa-f0-9]{64}$ ]] || fail "installed panel configuration is invalid"

  systemctl stop elynfaahost-panel.service || true
  busy="$(ss -H -ltnp "sport = :$panel_port" 2>/dev/null || true)"
  [[ -z "$busy" ]] || fail "port $panel_port is still occupied; stop that process, then rerun --resume: $busy"
  systemctl reset-failed elynfaahost-panel.service || true
  systemctl start elynfaahost-panel.service || fail "panel could not start; inspect journalctl -u elynfaahost-panel"

  healthy=0
  for _ in $(seq 1 60); do
    if curl --silent --fail "http://127.0.0.1:${panel_port}/api/v1/health" >/dev/null; then healthy=1; break; fi
    sleep 1
  done
  ((healthy == 1)) || fail "installed panel is not healthy; inspect journalctl -u elynfaahost-panel"

  if [[ ! -r /etc/elynfaahost/node.env ]]; then
    if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
      fail "Docker Engine is unavailable"
    fi
    log "Registering the local node"
    node_payload="$(printf '{"name":"%s-%s"}' "$(hostname -s | tr -cd 'A-Za-z0-9_.-')" "$(uname -m)")"
    node_response="$(curl --silent --show-error -X POST "http://127.0.0.1:${panel_port}/api/v1/nodes" -H "Authorization: Bearer $bootstrap_token" -H 'content-type: application/json' --data "$node_payload")" || fail "node registration request failed"
    node_values="$(printf '%s' "$node_response" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["node_id"], d["token"])')" || fail "node registration was rejected: $node_response"
    read -r node_id node_token <<<"$node_values"
    cat > /etc/elynfaahost/node.env <<EOF
ELYNS_PANEL_URL=http://127.0.0.1:$panel_port/
ELYNS_NODE_ID=$node_id
ELYNS_NODE_TOKEN=$node_token
ELYNS_HEARTBEAT_INTERVAL_SECONDS=30
ELYNS_DOCKER_SOCKET=/var/run/docker.sock
ELYNS_SERVER_ROOT=/var/lib/elynfaahost/node/servers
ELYNS_BACKUP_ROOT=/var/lib/elynfaahost/node/backups
RUST_LOG=info
EOF
    chown root:root /etc/elynfaahost/node.env
    chmod 0600 /etc/elynfaahost/node.env
  fi
  systemctl enable --now elynfaahost-node.service
  log "Partial installation resumed. Dashboard: http://127.0.0.1:${panel_port}/"
}

[[ "$PANEL_PORT" =~ ^[0-9]{1,5}$ ]] || fail "port must be 1-65535"
PANEL_PORT=$((10#$PANEL_PORT))
((PANEL_PORT >= 1 && PANEL_PORT <= 65535)) || fail "port must be 1-65535"
[[ "$PANEL_HOST" =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]] || fail "host must be an IPv4 address"
IFS=. read -r -a host_octets <<<"$PANEL_HOST"
for octet in "${host_octets[@]}"; do ((10#$octet <= 255)) || fail "host must be a valid IPv4 address"; done
[[ "$INSTALL_REF" =~ ^[A-Za-z0-9._/-]+$ && "$INSTALL_REF" != -* ]] || fail "invalid git ref"
[[ "$PREFIX" == /* && "$PREFIX" != / && "$PREFIX" =~ ^/[A-Za-z0-9_./-]+$ && "$PREFIX" != *"/../"* ]] || fail "prefix must be a simple absolute path"
[[ "$REPO_URL" =~ ^https://[A-Za-z0-9._/-]+(\.git)?$ ]] || fail "repository must be an HTTPS URL"

if [[ ! -r /etc/os-release ]]; then fail "cannot identify Linux distribution"; fi
# shellcheck disable=SC1091
source /etc/os-release
case "${ID:-}" in
  ubuntu) [[ "${VERSION_ID:-}" == "22.04" || "${VERSION_ID:-}" == "24.04" ]] || fail "supported: Ubuntu 22.04 and 24.04" ;;
  debian) [[ "${VERSION_ID:-}" == "12" ]] || fail "supported: Debian 12" ;;
  pop) [[ "${VERSION_ID:-}" == "22.04" || "${VERSION_ID:-}" == "24.04" ]] || fail "supported: Pop!_OS 22.04 and 24.04" ;;
  *) fail "unsupported distribution '${ID:-unknown}'. Supported: Ubuntu 22.04/24.04, Debian 12, Pop!_OS 22.04/24.04" ;;
esac
[[ "$(uname -m)" == "x86_64" || "$(uname -m)" == "aarch64" ]] || fail "supported architectures: x86_64 and aarch64"
if ! command -v systemctl >/dev/null 2>&1 || [[ ! -d /run/systemd/system ]]; then
  fail "systemd is required"
fi

if ((RESUME)); then
  resume_install
  exit 0
fi

if ((DRY_RUN)); then
  log "Dry run for ${PRETTY_NAME:-$ID}; no changes will be made."
  if ((SKIP_DOCKER)); then
    log "Would install build tools, Rust stable, and Node.js/npm; local Docker node setup is skipped."
  else
    log "Would install build tools, Rust stable, Node.js/npm, and Docker Engine if no Docker CLI is present."
  fi
  log "Would clone ${REPO_URL} at ref ${INSTALL_REF} into ${PREFIX}, build panel/daemon/frontend, create restricted service users, and install systemd units."
  if ((SKIP_DOCKER)); then
    log "Would generate a private bootstrap token and start the panel; node enrollment is skipped."
  else
    log "Would generate a private bootstrap token, start panel, enroll this host as a node and start its daemon."
  fi
  log "Panel bind: ${PANEL_HOST}:${PANEL_PORT}; dashboard URL: http://127.0.0.1:${PANEL_PORT}/"
  exit 0
fi

((EUID == 0)) || fail "run as root (for example: sudo bash install.sh)"
command -v apt-get >/dev/null || fail "apt-get is required on supported distributions"
command -v ss >/dev/null || fail "ss is required to check the panel port"
if ss -H -ltn "sport = :$PANEL_PORT" | grep -q .; then
  fail "port $PANEL_PORT is already in use; stop its current listener before installing"
fi
if [[ -e "$PREFIX" ]]; then
  [[ -d "$PREFIX/.git" ]] || fail "$PREFIX exists and is not an ElynFaaHost Git checkout"
  [[ "$(git -C "$PREFIX" remote get-url origin 2>/dev/null || true)" == "$REPO_URL" ]] || fail "$PREFIX belongs to a different Git remote"
  [[ "$(git -C "$PREFIX" status --porcelain)" == "" ]] || fail "$PREFIX has local changes; refusing to overwrite them"
  current_ref="$(git -C "$PREFIX" branch --show-current)"
  [[ "$current_ref" == "$INSTALL_REF" ]] || fail "$PREFIX is on ref '$current_ref', expected '$INSTALL_REF'"
  REUSE_CHECKOUT=1
fi
systemctl list-unit-files elynfaahost-panel.service >/dev/null 2>&1 && fail "an ElynFaaHost panel service already exists"
systemctl list-unit-files elynfaahost-node.service >/dev/null 2>&1 && fail "an ElynFaaHost node service already exists"
for existing_path in /var/lib/elynfaahost /etc/elynfaahost/panel.env /etc/elynfaahost/node.env /usr/local/bin/elynfaahost-panel /usr/local/bin/elynfaahost-node-daemon; do
  [[ ! -e "$existing_path" ]] || fail "$existing_path already exists; refusing to overwrite existing data or configuration"
done
for existing_account in elyn-panel elyn-node; do
  id "$existing_account" >/dev/null 2>&1 && fail "system account $existing_account already exists"
  getent group "$existing_account" >/dev/null && fail "system group $existing_account already exists"
done

if ((ASSUME_YES == 0)); then
cat <<EOF
This will install system packages and services on ${PRETTY_NAME:-$ID}.
It will create users elyn-panel and elyn-node, place source under $PREFIX,
install panel data under /var/lib/elynfaahost, and start systemd services.
  The panel binds to $PANEL_HOST:$PANEL_PORT. Docker Engine installation: $((1-SKIP_DOCKER)).
EOF
read -r -p "Continue? [y/N] " answer
[[ "$answer" == "y" || "$answer" == "Y" ]] || { log "Cancelled."; exit 0; }
fi

export DEBIAN_FRONTEND=noninteractive
log "Installing OS build/runtime dependencies"
apt-get -o Acquire::Retries=3 update
packages=(ca-certificates curl git build-essential pkg-config libssl-dev nodejs npm python3)
if ((SKIP_DOCKER == 0)) && ! command -v docker >/dev/null 2>&1; then packages+=(docker.io); fi
apt-get install -y -o Acquire::Retries=3 "${packages[@]}"

if ! command -v rustup >/dev/null 2>&1; then
  log "Installing Rustup stable toolchain"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
export PATH="/root/.cargo/bin:$PATH"
rustup toolchain install stable --profile minimal
rustup default stable

machine_arch="$(uname -m)"
if ((REUSE_CHECKOUT)); then
  log "Resuming clean checkout at ${PREFIX}; fetching latest ${INSTALL_REF}"
  git -C "$PREFIX" fetch --depth 1 origin "$INSTALL_REF"
  git -C "$PREFIX" checkout -B "$INSTALL_REF" FETCH_HEAD
else
  log "Fetching ${REPO_URL} (${INSTALL_REF})"
  git clone --depth 1 --branch "$INSTALL_REF" "$REPO_URL" "$PREFIX"
fi
log "Building Rust services and frontend (single Cargo job to limit memory use)"
(cd "$PREFIX" && CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=false cargo build --release --workspace -j 1)
(cd "$PREFIX/frontend" && npm ci && npm run check && npm run build)

install -o root -g root -m 0755 "$PREFIX/target/release/elynfaahost-panel" /usr/local/bin/elynfaahost-panel
install -o root -g root -m 0755 "$PREFIX/target/release/elynfaahost-node-daemon" /usr/local/bin/elynfaahost-node-daemon
getent group elyn-panel >/dev/null || groupadd --system elyn-panel
getent group elyn-node >/dev/null || groupadd --system elyn-node
id elyn-panel >/dev/null 2>&1 || useradd --system --gid elyn-panel --home-dir /var/lib/elynfaahost/panel --create-home --shell /usr/sbin/nologin elyn-panel
id elyn-node >/dev/null 2>&1 || useradd --system --gid elyn-node --home-dir /var/lib/elynfaahost/node --create-home --shell /usr/sbin/nologin elyn-node

install -d -o elyn-panel -g elyn-panel -m 0750 /var/lib/elynfaahost/panel
install -d -o elyn-node -g elyn-node -m 0750 /var/lib/elynfaahost/node/servers /var/lib/elynfaahost/node/backups
install -d -o root -g root -m 0750 /etc/elynfaahost
bootstrap_token="$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')"
cat > /etc/elynfaahost/panel.env <<EOF
ELYNS_HOST=$PANEL_HOST
ELYNS_PORT=$PANEL_PORT
ELYNS_DATABASE_URL=sqlite:///var/lib/elynfaahost/panel/panel.sqlite?mode=rwc
ELYNS_FRONTEND_ROOT=$PREFIX/frontend/dist
ELYNS_BOOTSTRAP_TOKEN=$bootstrap_token
RUST_LOG=info
EOF
chown root:root /etc/elynfaahost/panel.env
chmod 0600 /etc/elynfaahost/panel.env

cat > /etc/systemd/system/elynfaahost-panel.service <<EOF
[Unit]
Description=ElynFaaHost Panel
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=elyn-panel
Group=elyn-panel
EnvironmentFile=/etc/elynfaahost/panel.env
WorkingDirectory=$PREFIX
ExecStart=/usr/local/bin/elynfaahost-panel
Restart=on-failure
RestartSec=3
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/elynfaahost/panel
LockPersonality=true
RestrictSUIDSGID=true

[Install]
WantedBy=multi-user.target
EOF

if ((SKIP_DOCKER == 0)); then
  getent group docker >/dev/null || groupadd --system docker
  systemctl enable --now docker || fail "could not start Docker Engine"
  docker info >/dev/null 2>&1 || fail "Docker Engine is not reachable; inspect systemctl status docker"
  usermod -aG docker elyn-node
  cat > /etc/systemd/system/elynfaahost-node.service <<'EOF'
[Unit]
Description=ElynFaaHost Node Daemon
After=network-online.target docker.service elynfaahost-panel.service
Wants=network-online.target
Requires=docker.service elynfaahost-panel.service

[Service]
Type=simple
User=elyn-node
Group=elyn-node
SupplementaryGroups=docker
EnvironmentFile=/etc/elynfaahost/node.env
ExecStart=/usr/local/bin/elynfaahost-node-daemon
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/elynfaahost/node
LockPersonality=true
RestrictSUIDSGID=true

[Install]
WantedBy=multi-user.target
EOF
fi

systemctl daemon-reload
systemctl enable --now elynfaahost-panel.service

if ((SKIP_DOCKER == 0)); then
  log "Registering this host as the first node"
  ready=0
  for _ in $(seq 1 60); do
    if curl --silent --fail "http://127.0.0.1:${PANEL_PORT}/api/v1/health" >/dev/null; then ready=1; break; fi
    sleep 1
  done
  ((ready == 1)) || fail "panel did not become healthy; inspect journalctl -u elynfaahost-panel"
  node_payload="$(printf '{"name":"%s-%s"}' "$(hostname -s | tr -cd 'A-Za-z0-9_.-')" "$machine_arch")"
  node_response="$(curl --silent --show-error --fail -X POST "http://127.0.0.1:${PANEL_PORT}/api/v1/nodes" -H "Authorization: Bearer $bootstrap_token" -H 'content-type: application/json' --data "$node_payload")"
  node_values="$(python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["node_id"], d["token"])' <<<"$node_response")"
  read -r node_id node_token <<<"$node_values"
  cat > /etc/elynfaahost/node.env <<EOF
ELYNS_PANEL_URL=http://127.0.0.1:$PANEL_PORT/
ELYNS_NODE_ID=$node_id
ELYNS_NODE_TOKEN=$node_token
ELYNS_HEARTBEAT_INTERVAL_SECONDS=30
ELYNS_DOCKER_SOCKET=/var/run/docker.sock
ELYNS_SERVER_ROOT=/var/lib/elynfaahost/node/servers
ELYNS_BACKUP_ROOT=/var/lib/elynfaahost/node/backups
RUST_LOG=info
EOF
  chown root:root /etc/elynfaahost/node.env
  chmod 0600 /etc/elynfaahost/node.env
  systemctl enable --now elynfaahost-node.service
fi

cat <<EOF

ElynFaaHost install complete.
Dashboard: http://127.0.0.1:$PANEL_PORT/
First visit: enter the bootstrap token shown below and create an administrator account.
Bootstrap token: $bootstrap_token
Panel status: systemctl status elynfaahost-panel
Node status: $(if ((SKIP_DOCKER)); then echo 'not installed (--skip-docker)'; else echo 'systemctl status elynfaahost-node'; fi)
Logs: journalctl -u elynfaahost-panel -f

The panel is loopback-only by default. For remote access, configure a TLS reverse proxy
and firewall rules before changing ELYNS_HOST. Keep the bootstrap token private.
EOF
