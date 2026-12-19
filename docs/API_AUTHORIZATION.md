# API authorization

User authentication and granular server authorization are not implemented. The health endpoint is unauthenticated; node administration routes use the bootstrap secret, and heartbeat routes use per-node credentials. Before adding customer resources, verify identity, ownership, and server state on every API, WebSocket, and daemon path.

## Scoped API tokens

Authenticated users can manage their own API tokens with `GET`/`POST /api/v1/auth/tokens` and `DELETE /api/v1/auth/tokens/:token_id`. A create request accepts a name, one scope (`read`, `write`, or `admin`), and optional `expires_in_days` from 1 to 365. The raw bearer secret is returned only once; the database stores its SHA-256 digest. Send it as `Authorization: Bearer <token>`.

Scopes are capped by the account role: read-only users can issue `read`, operators can issue `read` or `write`, and administrators can also issue `admin`. Read tokens are limited to viewing server data; write tokens can perform server actions allowed by that user's existing permissions. Admin tokens still require an administrator account. Revoking a token takes effect immediately.
