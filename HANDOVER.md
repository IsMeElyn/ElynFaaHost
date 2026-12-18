# Handover

## Current state

The repository is at the first Phase 1 foundation slice. `apps/panel` is an Axum HTTP process that opens a SQLite pool and answers `GET /api/v1/health`. `frontend/` is a Svelte 4 + TypeScript static dashboard shell. `scripts/install.sh` is read-only diagnostics only.

## Layout

- `apps/panel/`: Rust panel process.
- `frontend/`: Svelte/Vite UI.
- `scripts/`: installer diagnostics and shell helpers.
- `docs/`: architecture, deployment, and handover documentation.
- `migrations/`: reserved for SQLx migrations; none exist yet.

## Commands

- Backend: `cargo run -p elynfaahost-panel`
- Frontend: `cd frontend && npm install && npm run dev`
- Checks: `cargo check --workspace`, `npm run check`, `npm run build`
- Installer diagnostics: `bash scripts/install.sh --dry-run`

Cargo, Rust, Node.js, and npm are absent here. The installer is read-only and can be inspected without root.

## Configuration

`ELYNS_HOST` (127.0.0.1), `ELYNS_PORT` (8080), `ELYNS_DATABASE_URL` (`sqlite://data/elynfaahost.db?mode=rwc`), and `RUST_LOG` (`info`).

## Decisions and limitations

- SQLite is the initial database; SQLx pool creation is present but migrations are not.
- The panel binds to loopback by default.
- Frontend currently presents empty states; actions are disabled and no server operations exist.
- Docker access, authentication, authorization, node daemon, and installation mutations are not implemented.
- Git author name/email are unset. Configure an author identity before committing; the remote must not be changed.

## Next steps

1. Verify dependencies/toolchains and correct compile issues.
2. Add config parsing/validation and an initial migration.
3. Connect frontend health indicator to `/api/v1/health` with loading/error states.
4. Expand installer diagnostics tests before any host-changing installation behavior.
5. Commit a verified foundation checkpoint and push only after verifying the remote branch state.
