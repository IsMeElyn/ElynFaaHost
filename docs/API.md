# API

## Health

`GET /api/v1/health` is unauthenticated and returns JSON fields `status` (`ok` or `degraded`) and `database` (`ok` or `error`).

## User sessions

`GET /api/v1/auth/status` reports whether initial setup is required. `POST /api/v1/auth/setup` accepts `{"username":"admin","password":"at least 12 characters"}` and requires the bootstrap bearer token. It creates the first administrator once; later setup requests return `409`. Passwords are hashed with Argon2id. Login failures use a per-username exponential cooldown after five failures (up to 32 seconds); cooldown state is in memory and resets when the panel restarts. `POST /api/v1/auth/login` accepts username/password and sets a 12-hour opaque session cookie (`HttpOnly`, `Secure`, `SameSite=Strict`). `GET /api/v1/auth/me` reports the active session user, and `POST /api/v1/auth/logout` revokes the server-side session. Management routes use the session after setup; bootstrap access is accepted only before the first administrator exists.

## User management

Administrators can list and create accounts with `GET/POST /api/v1/users`. New-user JSON is `{"username":"operator1","password":"at least 12 characters","role":"operator|readonly|admin"}`. `POST /api/v1/users/{user_id}/password` changes a password and revokes all sessions for that user. `POST /api/v1/users/{user_id}/role` accepts `{"role":"admin|operator|readonly"}`. `POST /api/v1/users/{user_id}/disable` disables the user and revokes sessions. The last active administrator cannot be demoted or disabled. Read-only users can view node data; server reads and mutations are scoped by ownership or explicit per-server grants. Owners and administrators can grant/revoke `view`, `console`, `console_input`, `power`, `config`, `files_read`, and `files_write` through `POST/DELETE /api/v1/servers/{server_id}/permissions` with `{"username":"user","permission":"view"}`. Node credentials and account management are administrator-only.

`GET /api/v1/audit?limit=100` returns the latest 1–200 audit records and is administrator-only. Records include the actor username, action, resource type/ID, and timestamp; secrets and passwords are never included.

## Node management

Node administration routes require an administrator session after initial setup. Before an administrator exists, the bootstrap token supports initial provisioning. The bootstrap token must be at least 32 characters and is not a user identity or general panel API token.

| Method | Path | Purpose |
| --- | --- | --- |
| `POST` | `/api/v1/nodes` | Register a node with JSON `{"name":"node name"}`; returns its UUID and a new node token once |
| `GET` | `/api/v1/nodes` | List node metadata; credentials are never returned |
| `POST` | `/api/v1/nodes/{node_id}/credentials` | Rotate an active node token; the previous token is invalidated |
| `DELETE` | `/api/v1/nodes/{node_id}/credentials` | Revoke the node credential |

`POST /api/v1/nodes/{node_id}/heartbeat` requires the per-node bearer token and JSON `{"protocol_version":1}`. Success is `204 No Content`; the panel records `last_seen_at` and marks that node `online`. Unknown, revoked, or invalid credentials receive `401`.

## Server management

These operator routes require a session after initial setup; bootstrap access is limited to the pre-setup state. Server ownership checks are still outstanding. `GET /api/v1/servers` lists server summaries. `GET /api/v1/servers/{server_id}` returns resource and startup configuration. `POST /api/v1/servers` creates a server record and queues container creation on an online node. Example body:

```json
{
  "node_id": "<node-uuid>",
  "name": "survival",
  "image": "itzg/minecraft-server:latest",
  "memory_bytes": 1073741824,
  "cpu_millis": 1000,
  "process_limit": 256,
  "startup_command": null,
  "environment": {"EULA": "TRUE"},
  "ports": [{"bind_address": "0.0.0.0", "host_port": 25565, "container_port": 25565, "protocol": "tcp"}]
}
```

Creation returns `202 Accepted` with the server record in `installing` state and its command ID. `POST /api/v1/servers/{server_id}/power` accepts `{"action":"start|stop|restart|kill"}` and returns `202`. Start is allowed from `offline`/`error`; stop, restart, and kill are allowed from `running`. Commands require the assigned node to be online. Results update server states to `offline`, `running`, or `error`; state changes are guarded by the current command ID so an older result cannot overwrite a newer action.

`POST /api/v1/servers/{server_id}/config` accepts the same configuration fields as server creation except `node_id` and `name`. It is allowed only while the server is `offline` or `error` and its node is online. The node recreates the container while retaining the server data directory; the server remains offline after success. Configuration is recorded when the operation is queued, and a failed node operation marks the server `error` for operator recovery.

Live console: `POST /api/v1/servers/{server_id}/console/ticket` returns a one-use WebSocket ticket valid for 60 seconds. Connect to `GET /api/v1/servers/{server_id}/console?ticket=...` using WebSocket. The node daemon polls active container logs and posts bounded batches to its authenticated `POST /api/v1/nodes/{node_id}/servers/{server_id}/console` route. Console lines are broadcast in memory and are not persisted. `POST /api/v1/servers/{server_id}/console/input` accepts `{"command":"say hello"}` for a running server; input is limited to one printable line up to 1024 bytes and is sent to the container's open stdin. Game image behavior varies, so the server must support stdin commands.

File manager operations are asynchronous node commands. `POST /api/v1/servers/{server_id}/files/list`, `/read`, `/mkdir`, `/delete`, and `/download` accept `{"path":"relative/path"}`; `/write` also accepts a `content` string, `/upload` accepts `content_base64`, and `/rename`, `/move`, `/copy`, `/archive`, and `/extract` accept `{"path":"source","destination":"target"}`. Each returns `202` and a command ID. Poll `GET /api/v1/nodes/{node_id}/commands/{command_id}` for completion and the `result` field. Node-side access is constrained to the server data directory, refuses traversal and symlink escapes, returns at most 500 directory entries, and reads/writes files up to 1 MiB. Writes replace files atomically. Delete removes files or empty directories only; copy supports regular files up to 1 MiB, while move and rename support files and directories. Archive/extract uses TAR format, rejects links and unsafe paths, and limits the archive, extracted payload, and entry count.

Node heartbeats may include host CPU, memory, load average, and uptime metrics. The panel validates and stores the latest sample and includes it in `GET /api/v1/nodes`; node samples are retained up to 20,160 per node. `GET /api/v1/nodes/{node_id}/metrics?range=1m|5m|1h|6h|24h|7d` returns bounded history. Every 30 seconds the node also samples Docker CPU, memory, and cumulative network counters for running servers and posts them to `POST /api/v1/nodes/{node_id}/servers/{server_id}/metrics`; the latest sample is included in server list/detail responses. Samples are retained up to 20,160 per server (about seven days at this interval). `GET /api/v1/servers/{server_id}/metrics?range=1m|5m|1h|6h|24h|7d` returns bounded history.

Node command delivery uses `GET /api/v1/nodes/{node_id}/commands` with the node bearer token. It leases at most one command for 60 seconds. `POST /api/v1/nodes/{node_id}/commands/{command_id}/result` reports `{"succeeded":true}` or `{"succeeded":false,"error":"..."}`; only the matching authenticated node can acknowledge it. The queued create payload is cleared after completion or revocation. `GET /api/v1/nodes/{node_id}/commands/{command_id}` returns command status to the bootstrap-token operator. Revoking a node fails its queued commands.

New credentials are 256-bit random values shown only in the create/rotate response. The panel stores only their SHA-256 digests. Never log or commit returned tokens. The daemon requires HTTPS for remote panel URLs and permits HTTP only for loopback development. Login throttling, audit logging, API tokens, server ownership/subuser permissions, and OpenAPI generation remain future work; protect bootstrap setup behind TLS and network controls.
