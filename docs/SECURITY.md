# Security

The panel binds to loopback and does not access Docker. Node provisioning routes use a bootstrap bearer token; node heartbeat routes use per-node random bearer tokens stored as SHA-256 digests. The node daemon requires HTTPS for remote panel URLs and permits HTTP only to loopback. User authentication/RBAC, sessions, CSRF, rate limits, audit logging, TLS termination, and offline detection are not implemented. Treat the application as a development preview and do not expose it to untrusted networks.

Never commit `.env` files, credentials, private keys, production databases, or customer data. The repository `.gitignore` excludes common local secrets and database artifacts.
