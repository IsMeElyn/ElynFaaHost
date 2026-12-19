# Security status

The panel binds to loopback by default and uses account sessions, role-based access, per-server permissions, login throttling, audit events, and scoped API tokens. API and node credentials are stored as SHA-256 digests; passwords use Argon2. The node daemon uses per-node credentials and requires HTTPS for remote panel URLs. Container defaults apply resource limits, non-root execution, dropped capabilities, no-new-privileges, and a read-only root filesystem.

Only the node daemon accesses the Docker socket. Docker socket access grants broad host control, so restrict daemon access and never expose the socket over TCP. Server data and backup roots must be protected. Optional database provisioning grants each generated account access only to its own database; firewall the database service to trusted hosts.

The panel does not terminate TLS. Keep it on loopback for local evaluation or use a reviewed HTTPS reverse proxy with strict network controls. The installer is diagnostics-only; no production hardening or security audit has been completed. Live Docker Engine and MySQL/MariaDB integration checks remain outstanding in this environment. Do not interpret passing tests as a security certification.
