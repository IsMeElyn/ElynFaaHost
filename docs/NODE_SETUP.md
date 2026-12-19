# Node setup

The daemon sends authenticated heartbeats and processes queued server lifecycle, configuration, console, and file commands using the local Docker runtime adapter. A reachable Docker Engine is required to run game servers.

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
| `ELYNS_DOCKER_SOCKET` | no | Docker Engine Unix socket; default `/var/run/docker.sock` |
| `ELYNS_SERVER_ROOT` | no | Host data root; default `/var/lib/elynfaahost/servers` |
| `ELYNS_BACKUP_ROOT` | no | Streaming backup root; default `/var/lib/elynfaahost/backups`. Mount a separate disk or remote filesystem here for off-node copies. |
| `ELYNS_CONTAINER_UID_GID` | no | Container process UID:GID; default `1000:1000`, root is rejected |

Start with `cargo run -p elynfaahost-node-daemon`. The process logs the node UUID and heartbeat failures, never the token. It exits on invalid config and handles Ctrl+C. Keep the token in a root-readable environment file or a secret manager; do not put it in shell history or service logs.

Run `cargo run -p elynfaahost-node-daemon -- --check-runtime` to verify the local Engine is reachable before enrollment. On each heartbeat, the daemon checks for one queued command and reports its result. Server creation and start/stop/restart/kill actions are available through the dashboard. The service account needs access to the Docker socket and server data root; Docker socket access grants broad host control. Production service installation and systemd unit generation are not implemented yet.
