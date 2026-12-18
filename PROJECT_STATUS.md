# Project status

**Stage:** Phase 3 — server management in progress (0.3.0-dev)

## Completed

- Repository inspected; it was empty and already connected to the configured `origin` remote.
- Initial Rust workspace and Axum panel source created, including SQLite connectivity and `/api/v1/health`.
- Initial Svelte 4 + TypeScript OLED-black dashboard shell created.
- Read-only Linux installer diagnostics and dry-run entry point added.
- Architecture, handover, ADR, and documentation structure started.
- Frontend now reads the real panel health endpoint and reports API/database status.
- Added health tests for available and closed database pools.
- Installer syntax, ShellCheck, and read-only dry-run passed.
- Rust format, check, tests (2 passed), and Clippy passed; frontend check and production build passed.
- Live `GET /api/v1/health` returned `{"status":"ok","database":"ok"}`.
- Lockfiles are present for reproducible Rust and frontend dependencies.
- Phase 1 foundation and verification changes are committed and pushed to `origin/main`.

## Phase 2 progress

- Added SQLx migration for node records and hashed credentials.
- Implemented bootstrap-secret-protected node provisioning, listing, credential rotation, and revocation.
- Added per-node bearer authentication for versioned heartbeat requests.
- Added a daemon client that requires HTTPS for remote panels and sends periodic heartbeats.
- Added SQLx integration tests for health, provisioning disablement, registration, heartbeat, rotation, and revocation; daemon tests verify loopback-only cleartext policy.
- Verified panel and daemon together against a temporary SQLite database; the panel recorded the node as online.
- Rust format, workspace checks, tests (4 passed), and Clippy passed with one build job.
- Code review now prevents stale concurrent credential rotations from replacing a newer credential.
- Checkpoint `27862a6` is committed and pushed to `origin/feature/node-heartbeat`; it is not merged to `main`.
- Added a Bollard runtime abstraction with container create and lifecycle methods and hardened configuration: non-root user, dropped capabilities, no-new-privileges, read-only root, per-server data/network, and memory/CPU/PID limits.
- Added a bootstrap-protected command enqueue API and per-node authenticated polling/result routes with 60-second leases. The daemon executes create/start/stop/restart/kill commands, supports retry-safe create/lifecycle behavior, and reports sanitized outcomes.
- Added tests for runtime hardening, validation, symlink escape protection, retry safety, command URL construction, queue authorization, leasing, acknowledgment, and duplicate-result rejection. Workspace tests passed (4 panel, 6 daemon).
- Phase 2 implementation is complete on `feature/docker-runtime`; Docker Engine is unavailable in this environment, so live Engine verification remains pending on a configured node.
- Added a server database model tied to nodes, operator-protected create/list/detail APIs, server startup/resource configuration, and queued creation on an online node.
- Added guarded start/stop/restart/kill API transitions; node results update server state transactionally and stale command results cannot replace newer state.
- Replaced the static dashboard with operator views for node registration, one-time node credentials, server creation/list/detail, resource and startup details, and lifecycle controls.
- Phase 3 live console, editable configuration after creation, delete/reinstall, and customer accounts/ownership remain outstanding.

## Known issues / blockers

- Rustup is installed under `~/.cargo/bin`, which is not in this agent shell's `PATH`; commands work when that directory is prepended.
- Installer currently performs diagnostics only; it does not install software or modify the host.
- Frontend server/node/metrics/activity data remains empty preview content.
- Live console, post-creation configuration editing, deletion/reinstall, file access, monitoring, and customer accounts/ownership are not implemented yet.
- Docker Engine create/start/stop/restart/kill has not been exercised against a live Engine in this environment.

## Next task

Continue Phase 3 with live console streaming and safe post-creation configuration updates. Then verify create/start/stop/restart/kill against a configured Docker Engine.
