# Node setup

# Node setup

The initial daemon currently sends heartbeats only. It does not control Docker or game servers.

## Provision on the panel

1. Set `ELYNS_BOOTSTRAP_TOKEN` to a private value of at least 32 characters. Generate one with `openssl rand -hex 32` and keep it out of logs and Git.
2. Restart the panel. Provisioning endpoints are disabled when this setting is absent or too short.
3. Call `POST /api/v1/nodes` with `{"name":"node-1"}` and the bootstrap bearer token. The response contains `node_id` and a per-node `token`; capture the token securely because it is not stored in plaintext and is returned only once.
4. Configure the node daemon with the values below. For non-loopback panel addresses, use an HTTPS URL with a valid certificate.

Node administration endpoints are listed in [API.md](API.md). Rotating the token invalidates the previous token immediately. Revocation permanently disables that node record; create a new node record to re-enroll it.

## Daemon configuration

| Variable | Required | Meaning |
| --- | --- | --- |
| `ELYNS_PANEL_URL` | yes | Panel base URL, for example `https://panel.example.test/` |
| `ELYNS_NODE_ID` | yes | UUID returned by node provisioning |
| `ELYNS_NODE_TOKEN` | yes | One-time per-node bearer credential |
| `ELYNS_HEARTBEAT_INTERVAL_SECONDS` | no | 5–300 seconds; default 30 |
| `RUST_LOG` | no | Tracing filter; default `info` |

Start with `cargo run -p elynfaahost-node-daemon`. The process logs the node UUID and heartbeat failures, never the token. It exits on invalid config and handles Ctrl+C. Keep the token in a root-readable environment file or a secret manager; do not put it in shell history or service logs.

The panel does not yet mark nodes offline after missed heartbeats, and the daemon has no systemd unit or runtime operations yet.
