# Handover

## Current state

Phase 1 foundation is implemented and verified. Phase 2 heartbeat is on `feature/node-heartbeat` at `27862a6`. The current working branch `feature/docker-runtime` adds a Bollard Docker adapter and authenticated queued start/stop/kill dispatch between panel and node. Tests cover the panel queue/authorization and runtime configuration. No live Docker Engine is available here, and server creation/listing is not implemented.

## Layout

- `apps/panel/`: Rust panel process.
- `apps/node-daemon/`: node heartbeat process and Docker runtime adapter.
- `frontend/`: Svelte/Vite UI.
- `scripts/`: installer diagnostics and shell helpers.
- `docs/`: architecture, deployment, and handover documentation.
- `migrations/`: embedded SQLx schema migrations; `0001_nodes.sql` is current.

## Commands

- Backend: `cargo run -p elynfaahost-panel`
- Frontend: `cd frontend && npm install && npm run dev`
- Checks: `cargo fmt --all -- --check`, `cargo check --workspace -j 1`, `cargo test --workspace -j 1`, `cargo clippy --workspace --all-targets -j 1 -- -D warnings`, frontend `npm run check` and `npm run build`
- Installer diagnostics: `bash scripts/install.sh --dry-run`
- Node daemon: configure `ELYNS_PANEL_URL`, `ELYNS_NODE_ID`, and `ELYNS_NODE_TOKEN`, then `cargo run -p elynfaahost-node-daemon`.

Phase 1 Rust/frontend checks and Phase 2 Rust tests/Clippy passed. Rustup binaries are installed in `~/.cargo/bin`, which must be added to `PATH` in shells that do not source `~/.cargo/env`. ShellCheck, Bash syntax, installer dry-run, and live health/node heartbeat requests passed. The workspace has four Rust tests across the panel and daemon.

Node protocol tests passed (4 panel tests); daemon tests passed (3 URL/lifecycle tests and 3 runtime tests). A live panel/daemon heartbeat round trip set the test node status to `online`. Docker Engine is not installed, so use `--check-runtime` only after configuring a local Engine. Use `cargo test --workspace -j 1`; an earlier parallel dependency build caused rustc to SIGSEGV in this constrained environment. Node provisioning and command enqueue require `ELYNS_BOOTSTRAP_TOKEN` of at least 32 characters.

## Configuration

`ELYNS_HOST` (127.0.0.1), `ELYNS_PORT` (8080), `ELYNS_DATABASE_URL` (`sqlite://data/elynfaahost.db?mode=rwc`), optional `ELYNS_BOOTSTRAP_TOKEN`, and `RUST_LOG` (`info`).

## Decisions and limitations

- SQLite is the initial database; migration `0001_nodes.sql` defines node credentials and heartbeat timestamps.
- The panel binds to loopback by default.
- Frontend currently presents empty states; actions are disabled and no server operations exist.
- Panel-driven Docker operations, user authentication/RBAC, offline timeout detection, and installation mutations are not implemented.
- Initial foundation checkpoint: `e3bc51d chore: initialize project foundation`.
- Git author identity is unset globally/locally; commits use explicit per-command identity `Codex <codex@localhost>`.

## Next steps

1. Add server creation/listing APIs and image policy so lifecycle commands target application-managed records.
2. Verify create/start/stop/remove against a real Docker Engine; it is absent in this environment.
3. Add node offline detection and audit events with bounded polling.
4. Expand installer diagnostics tests before any host-changing installation behavior.
