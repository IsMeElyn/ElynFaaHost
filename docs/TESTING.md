# Testing

The panel has unit tests for healthy and unavailable SQLite connections. Run `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings`. In `frontend/`, run `npm run check` and `npm run build`. Installer checks are `shellcheck -x scripts/install.sh scripts/lib/*.sh`, `bash -n scripts/install.sh scripts/lib/*.sh`, and `bash scripts/install.sh --dry-run`.

All commands above passed during Phase 1 foundation verification. `GET /api/v1/health` was also exercised against a running panel and returned `{"status":"ok","database":"ok"}`. Installer behavioral tests are required before any host-changing behavior is introduced.
