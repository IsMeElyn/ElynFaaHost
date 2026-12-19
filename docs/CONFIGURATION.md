# Configuration

The panel reads these environment variables at startup:

| Variable | Default | Meaning |
| --- | --- | --- |
| `ELYNS_HOST` | `127.0.0.1` | HTTP bind host |
| `ELYNS_PORT` | `8080` | HTTP port |
| `ELYNS_FRONTEND_ROOT` | `frontend/dist` | Built dashboard directory served by the panel |
| `ELYNS_DATABASE_URL` | `sqlite://data/elynfaahost.db?mode=rwc` | SQLx SQLite URL; local parent directories are created |
| `ELYNS_BOOTSTRAP_TOKEN` | unset | Required for initial admin setup and node provisioning; must be at least 32 characters |
| `ELYNS_SERVER_DATABASE_URL` | unset | Optional MySQL/MariaDB pool for per-server database provisioning; details in [DATABASE.md](DATABASE.md) |
| `RUST_LOG` | `info` | Tracing filter |

The panel uses account login, role checks, per-server permissions, and session cookies. Keep it bound to loopback for local evaluation. Remote deployment requires TLS termination and strict network access controls. See [NODE_SETUP.md](NODE_SETUP.md) for daemon configuration.
