# Testing

No automated tests have been added or run in this initial foundation. Once Rust and Node toolchains are present, run `cargo check --workspace`, `cargo test --workspace`, frontend `npm run check` and `npm run build`, plus the shell syntax check `bash -n scripts/install.sh scripts/lib/*.sh`. Installer behavioral tests are required before it changes the host.
