# Handover

## Current state

Phase 1 foundation is implemented and verified. Phase 2's node heartbeat slice is implemented and tested on branch `feature/node-heartbeat`, separate from `main`, at commit `27862a6`. `apps/panel` owns node provisioning and credentials; `apps/node-daemon` sends periodic heartbeats. The panel does not manage Docker yet.

## Layout

- `apps/panel/`: Rust panel process.
- `apps/node-daemon/`: node process, currently heartbeat client only.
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

Node protocol tests passed (3 panel tests and 1 daemon test), and a live panel/daemon heartbeat round trip set the test node status to `online`. Use `cargo test --workspace -j 1`; an earlier parallel dependency build caused rustc to SIGSEGV in this constrained environment. Node provisioning requires `ELYNS_BOOTSTRAP_TOKEN` of at least 32 characters.

## Configuration

`ELYNS_HOST` (127.0.0.1), `ELYNS_PORT` (8080), `ELYNS_DATABASE_URL` (`sqlite://data/elynfaahost.db?mode=rwc`), optional `ELYNS_BOOTSTRAP_TOKEN`, and `RUST_LOG` (`info`).

## Decisions and limitations

- SQLite is the initial database; migration `0001_nodes.sql` defines node credentials and heartbeat timestamps.
- The panel binds to loopback by default.
- Frontend currently presents empty states; actions are disabled and no server operations exist.
- Docker access, user authentication/RBAC, offline timeout detection, and installation mutations are not implemented.
- Initial foundation checkpoint: `e3bc51d chore: initialize project foundation`.
- Git author identity is unset globally/locally; commits use explicit per-command identity `Codex <codex@localhost>`.

## Next steps

1. Add a runtime interface and Docker adapter inside `apps/node-daemon`.
2. Test Docker argument/resource restrictions without exposing the Docker socket to the panel.
3. Verify lifecycle behavior against a real Docker Engine before marking that milestone complete.
4. Add node offline detection and audit events with bounded polling.
5. Expand installer diagnostics tests before any host-changing installation behavior.
