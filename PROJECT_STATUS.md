# Project status

**Stage:** Phase 2 — node heartbeat and Docker adapter in progress (0.2.0-dev)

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
- Added a Bollard runtime abstraction with container lifecycle methods and hardened configuration: non-root user, dropped capabilities, no-new-privileges, read-only root, per-server data/network, and memory/CPU/PID limits.
- Added tests for runtime configuration hardening, invalid configuration, symlink escape prevention, and safe command retries. Workspace tests passed (4 panel, 5 daemon).
- Runtime slice is being developed on `feature/docker-runtime`; Docker Engine is absent here, so live runtime verification is outstanding.
- Added a bootstrap-protected command enqueue API and per-node authenticated polling/result routes with 60-second leases. The daemon executes idempotent start/stop/kill commands and reports sanitized outcomes.
- Added panel tests for command authorization, lease polling, acknowledgment, and duplicate-result rejection.

## Known issues / blockers

- Rustup is installed under `~/.cargo/bin`, which is not in this agent shell's `PATH`; commands work when that directory is prepended.
- Installer currently performs diagnostics only; it does not install software or modify the host.
- Frontend server/node/metrics/activity data remains empty preview content.
- Node heartbeat timeout/offline detection is not implemented yet.
- Server creation/listing APIs, image policy, network cleanup, offline detection, and live Docker verification are not implemented. Lifecycle dispatch currently targets an existing managed container UUID.

## Next task

Add server creation/listing and validate lifecycle end to end against a real Docker Engine. Keep the panel isolated from the Docker Engine and do not claim production readiness until end-to-end verification.
