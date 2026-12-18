# Architecture

## Foundation layout

The workspace has the Rust panel at `apps/panel`, the node heartbeat daemon at `apps/node-daemon`, and the Svelte frontend at `frontend`. The panel owns HTTP routes, configuration, and its SQLite connection. The browser communicates with the panel's versioned REST API; it never receives runtime or Docker access.

## Target component boundaries

- **Panel:** authentication, authorization, API, persistence, coordination, and web UI delivery.
- **Node daemon:** sends authenticated heartbeats and hosts node-local runtime operations.
- **Runtime adapter:** a Bollard-backed Docker adapter runs in the daemon and talks to a local Unix socket. It is not yet wired to panel commands or server management APIs.

The runtime interface and Docker container configuration/lifecycle adapter exist. Panel-to-node command delivery and workload management are still planned. See [docs/DOCKER.md](docs/DOCKER.md) and the requirements in [docs/PROJECT_SPECIFICATION.md](docs/PROJECT_SPECIFICATION.md).

## Current request path

`GET /api/v1/health` checks the panel process and runs `SELECT 1` using its SQLite pool. The frontend displays API/database health. Node provisioning uses a bootstrap bearer token; each registered node gets a random token whose SHA-256 digest is stored by the panel. The daemon sends a versioned heartbeat using that per-node token.

## Security boundaries

The panel binds to `127.0.0.1` by default. The bootstrap token authorizes only node management routes; user authentication/RBAC is not implemented. The daemon allows cleartext only to loopback panel URLs and requires HTTPS remotely. No Docker socket is opened by the panel. Remote deployment still needs TLS termination and network restrictions.
