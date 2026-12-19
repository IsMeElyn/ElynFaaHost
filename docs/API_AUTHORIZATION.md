# API authorization

The panel supports initial administrator setup, account sessions, `admin`/`operator`/`readonly` roles, server ownership and granular server permissions, and scoped API tokens. Node daemon routes use separate per-node credentials. See [API.md](API.md), [SECURITY.md](SECURITY.md), and [INSTALLATION.md](INSTALLATION.md).

API tokens are managed with `GET`/`POST /api/v1/auth/tokens` and `DELETE /api/v1/auth/tokens/:token_id`. Scope is capped by account role: read-only users issue `read`, operators issue `read` or `write`, and admins may also issue `admin`. Tokens are stored as hashes, may expire after 1–365 days, and their secret appears only once. Server actions still require the owner's existing server permission. A `read` scope cannot perform write operations.

Unauthenticated API access is limited to health, auth status/login/setup, and the one-time WebSocket ticket flow after authenticated authorization. Keep the panel behind TLS and network access controls when accessed remotely.
