# Architecture

## Foundation layout

The initial workspace has one Rust binary package at `apps/panel` and one Svelte frontend at `frontend`. The panel owns HTTP routes, configuration, and its SQLite connection. The browser communicates with the panel's versioned REST API; it never receives runtime or Docker access.

## Target component boundaries

- **Panel:** authentication, authorization, API, persistence, coordination, and web UI delivery.
- **Node daemon:** node-local lifecycle, files, monitoring, backups, and runtime communication.
- **Runtime adapter:** isolates Docker-specific behavior behind a future interface.

The latter two components are planned and do not exist yet. See the requirements in [docs/PROJECT_SPECIFICATION.md](docs/PROJECT_SPECIFICATION.md).

## Current request path

`GET /api/v1/health` checks the panel process and runs `SELECT 1` using its SQLite pool. The current frontend does not call this route yet.

## Security boundaries

The panel binds to `127.0.0.1` by default. No authentication is implemented yet. No Docker socket is opened by the panel. Production exposure is not appropriate until authentication, TLS deployment guidance, and authorization are implemented.
