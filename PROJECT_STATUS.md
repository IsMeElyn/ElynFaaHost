# Project status

**Stage:** Phase 6 — advanced features in progress (0.6.0-dev)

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
- Added offline-only server configuration updates through an authenticated API and UI. Updates queue a `reconfigure` command; the node removes and recreates the container while retaining the server data directory. Migration `0005` extends the command action constraint.
- Added live stdout/stderr forwarding: the node polls running Docker logs every two seconds, sends bounded authenticated batches to the panel, and the panel streams them over a one-use-ticket WebSocket. The UI supports connection state, search, pause auto-scroll, clear, and reconnect; output remains in memory only.
- Added one-line server console input through the node command queue, restricted to running servers and printable commands up to 1024 bytes. New containers keep stdin open; the UI reports queued commands.
- Phase 3 implementation is complete for create/list/detail, lifecycle, startup/resource configuration, and live console. Docker Engine integration could not be exercised here.
- Connected safe directory listing, UTF-8 text read, and atomic text write through the authenticated node command queue, panel command-result API, and server UI. File access rejects traversal/symlink escapes, caps listings at 500 entries and text at 1 MiB; writes use a temporary file and atomic rename.
- Added Linux node host CPU, memory, load average, and uptime sampling to authenticated heartbeats. The panel validates/stores the latest sample and exposes it on the node list; the Nodes UI displays CPU, RAM, and load.
- Added Docker CPU, memory, and network counter samples for running containers every 30 seconds. The panel validates/stores the latest sample and exposes it on server list/detail; the server detail UI displays current CPU/RAM and RX/TX totals.
- Added bounded metric history retention (20,160 samples/server, about seven days), six range options, and lightweight CPU/memory graphs on server detail.
- Added matching bounded node metric history and range API; selecting a node displays CPU/memory history.
- Added bounded binary upload/download (1 MiB), directory creation, and file/empty-directory deletion to the async node file-operation pipeline. Uploads use base64 transport and atomic node-side writes; downloads stay within the same size cap. The server Files UI now exposes create directory, upload, download, and delete actions. Migration `0013` extends queued command actions.
- Added file/directory rename and move plus bounded regular-file copy, with source/destination validation on the node and UI actions. Migration `0014` extends queued command actions. Unit tests cover copy, rename, move, and traversal rejection.
- Added bounded TAR archive creation/extraction in the node command pipeline and Files UI. Archives and extracted payloads are capped at 1 MiB/500 entries; extraction rejects traversal paths and link entries. Migration `0015` extends queued command actions.
- Added panel console forwarding assertions for authenticated node stdout/stderr log ingestion; existing one-use ticket and WebSocket route remain connected to the dashboard console.
- Phase 4 is complete. Workspace tests, Clippy, Svelte checks, and production build passed. Docker-backed live metrics and console behavior still require a configured Engine for runtime validation.
- Phase 5 progress: one-time bootstrap-protected administrator setup, Argon2id password hashing, and opaque 12-hour server-side sessions with HttpOnly/Secure/SameSite cookies. Dashboard supports initial setup, login, session restore, logout, Users & Permissions, and Audit Logs. Management routes require sessions after setup. `admin`, `operator`, and `readonly` roles are enforced; node/account administration is admin-only and read-only users cannot mutate servers. Password reset/disable revokes sessions, and the last admin cannot be demoted or disabled. Login failures receive bounded per-username cooldowns. Audit records cover account, node credential, server lifecycle/config, console input, and file operations; secrets are excluded. Server creation assigns an owner, listings are scoped, and server APIs require ownership or granular grants; owners/admins can manage grants from the server UI. Tests cover setup, login, roles, revocation, last-admin protection, throttling, ownership, and grants.
- Phase 5 is complete for account/session security, RBAC, ownership/grants, node credentials, login cooldowns, and audit logging. Workspace tests and Clippy passed; Svelte check and production build passed. Review cookie/TLS and in-memory throttling behavior during deployment.

## Known issues / blockers

- Rustup is installed under `~/.cargo/bin`, which is not in this agent shell's `PATH`; commands work when that directory is prepended.
- Installer currently performs diagnostics only; it does not install software or modify the host.
- Recent event feed and richer per-server activity views are not implemented; monitoring graphs and bounded metric history are connected.
- Scoped API tokens and configurable audit retention remain outstanding; these are continuing security backlog items.
- Server deletion/reinstall and customer accounts/ownership are not implemented yet.
- Docker Engine create/start/stop/restart/kill has not been exercised against a live Engine in this environment.
- Docker Engine reconfiguration has not been exercised against a live Engine. If recreation fails after removing the old container, the persistent server directory remains, and the panel marks the server `error` for recovery.
- Backup storage defaults to the same node; configure `ELYNS_BACKUP_ROOT` to use a mounted separate or off-node volume. Backups are limited to 100 GiB and 100,000 entries.
- Per-node TCP/UDP port allocations are recorded and checked for conflicting host bindings during server create and offline reconfiguration; the Nodes view lists active reservations.
- Added an administrator-managed server template catalog with metadata, Docker image, startup command, environment/port defaults, resource defaults, supported version labels, import/export API, and template selection during server creation. The node pulls the chosen image before provisioning.

## Next task

Manual and scheduled streaming server backup creation, listing, deletion, restore, and configurable retention are implemented. Schedules are persistent, wait for an online node and offline server, and can retain 1–100 snapshots; manual backups honor a configured retention count. Per-node network allocation tracking and port conflict validation are implemented. Template profiles and image-based provisioning are implemented. Continue Phase 6 with per-server database provisioning and scoped API tokens. Expanded product backlog: configurable audit retention, server deletion/reinstall, subscriptions, and SFTP. Verify Docker-backed behavior against a configured Engine when available.
