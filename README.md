# ElynFaaHost

ElynFaaHost is a lightweight game server management platform. Its first milestone establishes a Rust panel foundation, a Svelte interface, and safe installation diagnostics.

## Development status

This repository is at the Phase 1 foundation stage. See [PROJECT_STATUS.md](PROJECT_STATUS.md), [HANDOVER.md](HANDOVER.md), and [docs/README.md](docs/README.md) before continuing.

## Development

Prerequisites: stable Rust with Cargo, and Node.js with npm. Run the panel with `cargo run -p elynfaahost-panel`; run the frontend from `frontend/` with `npm install` followed by `npm run dev`. The frontend currently provides the visual shell; API integration is a later milestone.

The backend reads `ELYNS_HOST`, `ELYNS_PORT`, and `ELYNS_DATABASE_URL` (defaults: `127.0.0.1`, `8080`, and `sqlite://data/elynfaahost.db?mode=rwc`). See [configuration](docs/CONFIGURATION.md).

## Installer

The repository installer currently supports read-only diagnostics and dry-run previews. It does not install packages or modify system services yet. Inspect it before use: `bash scripts/install.sh --dry-run`.

## License

No license has been selected yet.
