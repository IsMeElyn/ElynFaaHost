# API

## Health

`GET /api/v1/health` is unauthenticated and returns JSON fields `status` (`ok` or `degraded`) and `database` (`ok` or `error`).

## Node management

Node administration routes require `Authorization: Bearer <ELYNS_BOOTSTRAP_TOKEN>`. The bootstrap token must be at least 32 characters. It is a temporary provisioning control and is not a user identity or general panel API token.

| Method | Path | Purpose |
| --- | --- | --- |
| `POST` | `/api/v1/nodes` | Register a node with JSON `{"name":"node name"}`; returns its UUID and a new node token once |
| `GET` | `/api/v1/nodes` | List node metadata; credentials are never returned |
| `POST` | `/api/v1/nodes/{node_id}/credentials` | Rotate an active node token; the previous token is invalidated |
| `DELETE` | `/api/v1/nodes/{node_id}/credentials` | Revoke the node credential |

`POST /api/v1/nodes/{node_id}/heartbeat` requires the per-node bearer token and JSON `{"protocol_version":1}`. Success is `204 No Content`; the panel records `last_seen_at` and marks that node `online`. Unknown, revoked, or invalid credentials receive `401`.

`POST /api/v1/nodes/{node_id}/commands` is operator/bootstrap-token protected and accepts `{"server_id":"<uuid>","action":"start|stop|kill"}`. It queues a command and returns `202` with `command_id`. `GET` on that route requires the node bearer token and returns at most one leased command. The lease expires after 60 seconds so a daemon restart can retry it. `POST /api/v1/nodes/{node_id}/commands/{command_id}/result` reports `{"succeeded":true}` or `{"succeeded":false,"error":"..."}`; only the matching authenticated node can acknowledge its command. Revoking a node fails its queued commands. These routes do not create server records or containers; `server_id` must identify an existing container managed by the node runtime.

New credentials are 256-bit random values shown only in the create/rotate response. The panel stores only their SHA-256 digests. Never log or commit returned tokens. The daemon requires HTTPS for remote panel URLs and permits HTTP only for loopback development. User authentication, RBAC, rate limiting, audit logging, and OpenAPI generation remain future work; protect the bootstrap routes behind TLS and network controls.
