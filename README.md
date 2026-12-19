# ElynFaaHost

ElynFaaHost is a lightweight game server management platform. Its first milestone establishes a Rust panel foundation, a Svelte interface, and safe installation diagnostics.

## Development status

Phases 1–6 are implemented; Phase 7 production readiness is in progress. See [PROJECT_STATUS.md](PROJECT_STATUS.md), [HANDOVER.md](HANDOVER.md), and [docs/README.md](docs/README.md) for scope and verification status.

## Development

Prerequisites: stable Rust with Cargo, and Node.js with npm. Run the panel with `cargo run -p elynfaahost-panel`; run the frontend from `frontend/` with `npm install` followed by `npm run dev`. Run the node heartbeat daemon with `cargo run -p elynfaahost-node-daemon` after configuring node credentials.

The panel reads `ELYNS_HOST`, `ELYNS_PORT`, `ELYNS_DATABASE_URL`, and optional `ELYNS_BOOTSTRAP_TOKEN` (defaults: `127.0.0.1`, `8080`, and `sqlite://data/elynfaahost.db?mode=rwc`). See [configuration](docs/CONFIGURATION.md) and [node setup](docs/NODE_SETUP.md).

## Installer

For local evaluation, follow [docs/INSTALLATION.md](docs/INSTALLATION.md). The repository installer currently supports read-only diagnostics and dry-run previews; it does not install packages or modify system services. `bash scripts/smoke-test.sh` exercises panel startup and core authentication flows with temporary state.

## License

No license has been selected yet.
