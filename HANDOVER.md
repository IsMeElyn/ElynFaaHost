# Handover

## Current state

Phases 1–6 are implemented on `feature/docker-runtime`; Phase 7 is active. The latest installation/use milestone adds a local panel smoke test and updates setup, deployment, configuration, node, and upgrade guidance.

Checks run during this milestone:

- `cargo test --workspace -j 2`: 21 passed.
- `bash scripts/install.sh --dry-run`: passed; diagnostic only, no changes made.
- `bash scripts/smoke-test.sh`: passed through panel health/migrations, admin setup, login, session and scoped API token use, scope denial, and immediate revocation.
- `npm run check` and `npm run build` in `frontend/`: passed on the preceding milestone.

## Start locally

See [docs/INSTALLATION.md](docs/INSTALLATION.md). The panel runs on `127.0.0.1:8080` with SQLite by default. The Vite app runs from `frontend/` and proxies API calls to that panel. Initial administrator setup requires `ELYNS_BOOTSTRAP_TOKEN`. `bash scripts/smoke-test.sh` uses an isolated temporary database and cleans it up on exit.

## Important limits

- The installer is read-only diagnostics. It does not install packages or configure systemd/users/firewall.
- No Docker Engine was available for live node/container validation. No live MySQL/MariaDB service was available for provisioning validation.
- Do not expose the panel remotely without HTTPS and network restrictions.
- Untracked user-owned `Master Prompt.txt`, `package.json`, and `package-lock.json` are intentionally excluded from commits.

## Next work

Continue Phase 7 with a reviewed Linux install/service procedure, supported distribution matrix, and upgrade/rollback exercise. Then validate node enrollment and server lifecycle against a Docker-enabled host.
