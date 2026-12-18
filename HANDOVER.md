# Handover

## Current state

Phase 1 foundation is implemented and verified. `apps/panel` is an Axum HTTP process that opens a SQLite pool and answers `GET /api/v1/health`. `frontend/` is a Svelte 4 + TypeScript dashboard shell that displays live API/database health; server metrics and navigation remain preview-only. `scripts/install.sh` is read-only diagnostics only.

## Layout

- `apps/panel/`: Rust panel process.
- `frontend/`: Svelte/Vite UI.
- `scripts/`: installer diagnostics and shell helpers.
- `docs/`: architecture, deployment, and handover documentation.
- `migrations/`: reserved for SQLx migrations; none exist yet.

## Commands

- Backend: `cargo run -p elynfaahost-panel`
- Frontend: `cd frontend && npm install && npm run dev`
- Checks: `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, frontend `npm run check` and `npm run build`
- Installer diagnostics: `bash scripts/install.sh --dry-run`

All listed Rust and frontend checks passed in this workspace. Rustup binaries are installed in `~/.cargo/bin`, which must be added to `PATH` in shells that do not source `~/.cargo/env`. ShellCheck, Bash syntax, installer dry-run, and a live HTTP health request passed. Rust currently has two unit tests for healthy and unavailable database states.

## Configuration

`ELYNS_HOST` (127.0.0.1), `ELYNS_PORT` (8080), `ELYNS_DATABASE_URL` (`sqlite://data/elynfaahost.db?mode=rwc`), and `RUST_LOG` (`info`).

## Decisions and limitations

- SQLite is the initial database; SQLx pool creation is present but migrations are not.
- The panel binds to loopback by default.
- Frontend currently presents empty states; actions are disabled and no server operations exist.
- Docker access, authentication, authorization, node daemon, and installation mutations are not implemented.
- Initial foundation checkpoint: `e3bc51d chore: initialize project foundation`.
- Git author identity is unset globally/locally; commits use explicit per-command identity `Codex <codex@localhost>`.

## Next steps

1. Start Phase 2 with a design for authenticated panel-to-node communication and node credential rotation/revocation.
2. Add the node daemon only after the protocol and trust boundaries are documented.
3. Keep Docker operations inside the node daemon and add integration tests before exposing lifecycle APIs.
4. Expand installer diagnostics tests before any host-changing installation behavior.
