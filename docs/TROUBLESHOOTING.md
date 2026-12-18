# Troubleshooting

- **Cargo not found:** install a Rust stable toolchain before running the panel.
- **npm not found:** install Node.js/npm before using the frontend.
- **Port unavailable:** set `ELYNS_PORT` to an unused port and update the frontend proxy if needed.
- **SQLite open error:** ensure the configured database parent directory is writable by the panel process.
- **Installer privilege warning:** diagnostics are read-only and can run without root; any future host changes will require explicit privilege handling.
