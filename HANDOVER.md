# Handover

## Current state

Phases 1–6 are implemented on `feature/docker-runtime`; Phase 7 is active. The panel now serves the built dashboard, and `scripts/install.sh` can build/install the panel, UI, Docker node daemon, systemd services, and local node enrollment on supported Debian-family Linux.

Checks run during this milestone:

- `cargo test --workspace -j 2`: 21 passed.
- `bash scripts/install.sh --dry-run`: passed; diagnostic only, no changes made.
- `bash scripts/smoke-test.sh`: passed through panel health/migrations, admin setup, login, session and scoped API token use, scope denial, and immediate revocation.
- `bash scripts/install.sh --dry-run` (with and without `--skip-docker`), shell syntax, Cargo check, Svelte check/build, and static-dashboard smoke check passed.
- `cargo build --release --workspace` passed; release panel binary passed the full disposable smoke flow.
- Installer release builds now serialize Cargo jobs and resume a clean checkout after compiler failure; the serial release command passed here.
- `npm run check` and `npm run build` in `frontend/`: passed on the preceding milestone.

## Installation

The automated installer currently targets Ubuntu/Pop!_OS 22.04/24.04 and Debian 12, x86_64/aarch64. Review `scripts/install.sh`, run its dry-run, then use `sudo bash scripts/install.sh`. It installs packages and modifies system services, so run only on a host intended for ElynFaaHost. A clean-VM full installation has not yet been exercised.

## Start locally

See [docs/INSTALLATION.md](docs/INSTALLATION.md). The panel runs on `127.0.0.1:8080` with SQLite by default. The Vite app runs from `frontend/` and proxies API calls to that panel. Initial administrator setup requires `ELYNS_BOOTSTRAP_TOKEN`. `bash scripts/smoke-test.sh` uses an isolated temporary database and cleans it up on exit.

## Important limits

- The installer installs packages and configures users/services, but does not configure a public TLS proxy or firewall.
- No Docker Engine was available for live node/container validation. No live MySQL/MariaDB service was available for provisioning validation.
- Do not expose the panel remotely without HTTPS and network restrictions.
- Untracked user-owned `Master Prompt.txt`, `package.json`, and `package-lock.json` are intentionally excluded from commits.

## Next work

Continue Phase 7 with a reviewed Linux install/service procedure, supported distribution matrix, and upgrade/rollback exercise. Then validate node enrollment and server lifecycle against a Docker-enabled host.
