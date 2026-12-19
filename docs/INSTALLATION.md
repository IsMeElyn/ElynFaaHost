# Installation and first run

## Supported setup for evaluation

The repository currently supports a local source checkout for development and evaluation. It does not yet install system packages, create a system user, write systemd units, configure a firewall, or install Docker. The read-only host diagnostic is `bash scripts/install.sh --dry-run`; it checks the current machine and changes nothing.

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
