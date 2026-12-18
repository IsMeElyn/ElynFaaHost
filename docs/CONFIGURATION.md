# Configuration

The panel reads environment variables directly at startup:

| Variable | Default | Meaning |
| --- | --- | --- |
| `ELYNS_HOST` | `127.0.0.1` | HTTP bind host |
| `ELYNS_PORT` | `8080` | HTTP port |
| `ELYNS_DATABASE_URL` | `sqlite://data/elynfaahost.db?mode=rwc` | SQLx SQLite URL |
| `RUST_LOG` | `info` | Tracing filter |

The current implementation creates the parent directory for a local SQLite URL. A typed configuration layer and validation are future work. Do not bind publicly before authentication is implemented.
