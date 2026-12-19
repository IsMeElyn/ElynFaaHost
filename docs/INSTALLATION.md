# Installation and first run

## Automated single-host installation

The installer supports Ubuntu 22.04/24.04, Pop!_OS 22.04/24.04, and Debian 12 on x86_64/aarch64 with systemd. It installs build dependencies, Rust stable, Node.js/npm, Docker Engine (`docker.io`) when needed, builds the panel/dashboard/node daemon from this repository using one Cargo job to limit memory use, creates separate restricted service users, installs systemd services, provisions a local node, and prints a one-time bootstrap token. It binds the panel to loopback by default. If a build fails, a rerun can resume a clean installer-created checkout at `/opt/elynfaahost` without overwriting local changes.

From a cloned checkout, inspect the plan first, then install as root:

```sh
bash scripts/install.sh --dry-run
sudo bash scripts/install.sh
```

The default source ref is `feature/docker-runtime`; override with `--ref`. The installer refuses to overwrite unrelated data and checks that the selected panel port is free before making changes. It asks for confirmation before installing packages or enabling services. A partial install caused by a busy port can be continued with `--resume` after freeing the port. To use the GitHub source directly, download and inspect the script before running it:

```sh
curl -fsSLo /tmp/elynfaahost-install.sh https://raw.githubusercontent.com/IsMeElyn/ElynFaaHost/feature/docker-runtime/scripts/install.sh
less /tmp/elynfaahost-install.sh
sudo bash /tmp/elynfaahost-install.sh
```

For a one-command install from the published repository script (runs as root and skips the prompt):

```sh
curl -fsSL https://raw.githubusercontent.com/IsMeElyn/ElynFaaHost/feature/docker-runtime/scripts/install.sh | sudo bash -s -- --yes
```

After installation, open `http://127.0.0.1:8080/` on the server and create the first administrator with the printed bootstrap token. The node daemon is enrolled and starts automatically. Check services with `systemctl status elynfaahost-panel elynfaahost-node` and logs with `journalctl -u elynfaahost-panel -f`. This automated install has not yet been exercised on a clean supported VM; run `--dry-run` first and review all host changes.

The installer does not configure a public reverse proxy, TLS, firewall, or optional MySQL/MariaDB provisioning. Do not expose the loopback panel directly to the Internet. Use a reviewed HTTPS reverse proxy and firewall policy for remote access.

## Local source evaluation

For manual development from a checkout, use the commands below. `bash scripts/install.sh --dry-run` is read-only and reports supported host/dependency information.

### Prerequisites

- Linux x86_64 or arm64 for the node daemon; the panel also builds on supported Rust platforms.
- Rust stable with Cargo (the workspace declares Rust 1.78 as its minimum).
- Node.js and npm for the web UI.
- Docker Engine on any machine used as a game-server node, with the daemon account allowed to access its socket. Docker socket access grants broad host control.
- Python 3 for the end-to-end panel smoke test.

### Start the panel

From the repository root:

```sh
export ELYNS_HOST=127.0.0.1
export ELYNS_PORT=8080
export ELYNS_DATABASE_URL='sqlite://data/elynfaahost.db?mode=rwc'
export ELYNS_BOOTSTRAP_TOKEN="$(openssl rand -hex 32)"
cargo run -p elynfaahost-panel
```

Keep the bootstrap token private. On first visit, open `http://127.0.0.1:8080` (or start Vite as below), enter the bootstrap token, and create the first administrator. The panel binds to loopback by default and uses SQLite. Set `ELYNS_SERVER_DATABASE_URL` only if you want optional per-server MySQL/MariaDB provisioning; see [DATABASE.md](DATABASE.md).

### Start the web UI

In another terminal:

```sh
cd frontend
npm ci
npm run dev
```

Open the local URL Vite prints (normally `http://127.0.0.1:5173`). Vite proxies `/api` to the panel at `127.0.0.1:8080`. For a production frontend bundle, run `npm run check && npm run build` in `frontend/`; serving and TLS termination for that bundle must be configured separately.

### Verify the install and basic use

From the repository root:

```sh
bash scripts/install.sh --dry-run
bash scripts/smoke-test.sh
```

The smoke test builds/runs a panel against a fresh temporary SQLite database, checks migrations and health, creates the first administrator, logs in, creates and revokes a scoped API token, and confirms a read-only token cannot provision a node. It stops the process and removes its temporary database on completion. It does not install host services or require Docker.

To exercise an actual game server, register a node from the panel and configure `ELYNS_PANEL_URL`, `ELYNS_NODE_ID`, and the one-time `ELYNS_NODE_TOKEN` on a Linux host with Docker Engine. See [NODE_SETUP.md](NODE_SETUP.md). Keep the panel on loopback for local evaluation; remote access requires HTTPS and network access controls.
