# Changelog

## Unreleased

- Added initial Rust/Axum + SQLite panel foundation and health endpoint.
- Added OLED-black Svelte dashboard shell.
- Added read-only installer diagnostics and initial project documentation.
- Connected dashboard API/database health status to the real health endpoint.
- Added tests for health behavior, dependency lockfiles, and enabled TypeScript preprocessing for production builds.
- Added authenticated node provisioning and heartbeat protocol, credential rotation/revocation, SQLx migration, and initial node daemon client.
- Added a Bollard Docker adapter to the node daemon with isolated container configuration, resource limits, local data directories, and a runtime CLI health check.
- Added a leased node command queue for authenticated start/stop/kill actions, daemon execution/result reporting, and cancellation on credential revocation.
- Extended the command queue with container creation specs and operator command status lookup, completing the Phase 2 implementation surface.
- Added operator server records, container provisioning, server detail/configuration APIs, guarded power transitions, and a dashboard for server/node administration.
