# Project status

**Stage:** Phase 7 — production readiness in progress (`feature/docker-runtime`)

## Completed

- Phases 1–6 implementation: Rust/Axum panel, Svelte UI, node daemon and Docker runtime integration, authentication/RBAC, audit, metrics, files, backups/scheduling, templates, network allocations, per-server MySQL/MariaDB provisioning, and scoped API tokens.
- Local source-based setup instructions and a disposable panel smoke test are available in `docs/INSTALLATION.md` and `scripts/smoke-test.sh`.
- Installer dry-run passed on Pop!_OS 24.04 LTS; it is diagnostics-only and made no host changes.
- `cargo test --workspace -j 2`: 21 tests passed (11 node library, 4 daemon, 6 panel).
- Panel smoke test passed: startup/migrations, initial admin setup, login, session auth, token create/use/scope denial/revoke.
- Previous checks passed: Cargo Clippy, Svelte check, and production frontend build.

## Current limitations

- No production installer, systemd units, system account setup, or automated upgrade/rollback command.
- Docker Engine is unavailable in the current environment, so real container lifecycle and node enrollment remain unverified here.
- MySQL/MariaDB provisioning is optional and was not exercised against a live database service.
- Deployment guidance still requires a human-reviewed security and operational pass before exposing the panel.

## Next milestone

Make installation repeatable beyond the developer checkout: define supported Linux distributions, add non-destructive install/upgrade tooling and service configuration, and exercise node enrollment plus Docker-backed server lifecycle on a host with Docker Engine.
