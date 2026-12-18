# Development

Prerequisites are Rust stable/Cargo and Node.js/npm. Run `cargo fmt --all -- --check`, `cargo check --workspace -j 1`, `cargo test --workspace -j 1`, and `cargo clippy --workspace --all-targets -j 1 -- -D warnings`; from `frontend/`, run `npm run check` and `npm run build`. If Rustup is not on the shell path, source `~/.cargo/env` first.

Keep changes scoped to the current milestone, preserve the dark palette, and update `PROJECT_STATUS.md` and `HANDOVER.md` when meaningful progress occurs. See the project specification for the commit protocol.
