# Testing

The panel tests health, bootstrap-token disablement, node registration, heartbeat authentication, credential rotation, and revocation. The daemon tests cleartext URL policy. Run `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace -j 1`, and `cargo clippy --workspace --all-targets -j 1 -- -D warnings`. In `frontend/`, run `npm run check` and `npm run build`. Installer checks are `shellcheck -x scripts/install.sh scripts/lib/*.sh`, `bash -n scripts/install.sh scripts/lib/*.sh`, and `bash scripts/install.sh --dry-run`.

The Rust workspace tests, format check, and Clippy passed (3 panel tests, 1 daemon test) using one Cargo build job. A live panel/daemon round trip also verified node registration and heartbeat. Installer behavioral tests are required before any host-changing behavior is introduced.
