# Testing

Run the workspace and frontend checks from the repository root:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace -j 2
cargo clippy --workspace --all-targets -- -D warnings
cd frontend
npm ci
npm run check
npm run build
```

For a local install/use smoke test, run `bash scripts/install.sh --dry-run` and `bash scripts/smoke-test.sh`. The smoke test creates an isolated temporary SQLite database and verifies panel startup/migrations, initial admin setup, login/session auth, scoped API token use, denial of a write through a read token, and immediate token revocation.

Current environment verification: 21 Rust tests pass; installer syntax and dry-run pass; panel smoke flow (including static dashboard serving) passes; Svelte checks/build pass. The full privileged installer has not been executed on a clean VM. A real Docker Engine and a live MySQL/MariaDB server were not available, so container lifecycle, node enrollment against Docker, and database provisioning require additional host-backed integration verification. Performance profiling and a dedicated security review remain Phase 7 work.
