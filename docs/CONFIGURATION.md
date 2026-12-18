# Configuration

The panel reads environment variables directly at startup:

| Variable | Default | Meaning |
| --- | --- | --- |
| `ELYNS_HOST` | `127.0.0.1` | HTTP bind host |
| `ELYNS_PORT` | `8080` | HTTP port |
| `ELYNS_DATABASE_URL` | `sqlite://data/elynfaahost.db?mode=rwc` | SQLx SQLite URL |
| `ELYNS_BOOTSTRAP_TOKEN` | unset | Enables node provisioning when at least 32 characters; treat as an administrator secret |
| `RUST_LOG` | `info` | Tracing filter |

The current implementation creates the parent directory for a local SQLite URL. Node management routes require the bootstrap token; user authentication/RBAC is not implemented. Do not expose the panel without TLS and strict network access controls.
