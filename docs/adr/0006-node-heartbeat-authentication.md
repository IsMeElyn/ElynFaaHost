# ADR 0006: Node heartbeat authentication

- **Status:** Accepted for the initial Phase 2 slice
- **Context:** The panel and node daemon need a small authenticated control channel before lifecycle commands exist. Tokens must be independently revocable and must not be stored in plaintext.
- **Decision:** An operator-provided bootstrap bearer secret protects node provisioning routes. The panel generates a 256-bit per-node token, returns it only during creation/rotation, and stores its SHA-256 digest. The daemon uses that bearer token for protocol-versioned heartbeats. The daemon rejects non-HTTPS remote panel URLs; cleartext is allowed only for loopback development.
- **Alternatives considered:** One shared token for all nodes (cannot isolate revocation); credentials stored in plaintext (unnecessary exposure); unauthenticated registration (allows node impersonation); mutual TLS (strong option, but requires certificate issuance/rotation infrastructure not yet present).
- **Consequences:** Bootstrap and node credentials must be provisioned securely out of band. Bootstrap-protected endpoints are not a replacement for panel user authentication/RBAC. User authorization, rate limiting, audit logs, node offline detection, TLS termination, and command signing remain required before production use.
